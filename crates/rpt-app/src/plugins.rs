// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! WASM plugins: structure diff and mergers (wave 3, strand G; interface).
//!
//! Plugins are WebAssembly modules run by the kit's `tk-plugin-host` (wasmi, fuel, memory limit,
//! a fresh instance per call; tailor-kit `w3/plugin-host`). RepoTailor's plugin API v1
//! (`crates/rpt-plugins/API.md`, strand G) has two contributions: a `differ` (old and new bytes
//! of a file → a [`StructureDiff`]) and a `merger` (base, ours, theirs → merged bytes or
//! conflicts), each for path patterns. Mergers reach every merge through the kit's `FileMerger`
//! (seam N1): `crate::git::open` sets [`file_merger`]. A plugin that fails, runs out of fuel or
//! time falls back to the line diff or line merge with a hint. v1 plugins have no network, no
//! files and no storage. Installed plugins live in `<config>/plugins/`, the bundled ones
//! (`structure`, `lockfile`) ship with the app and are on by default.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use rpt_plugins::{DiffOutcome, Registry};

use serde::{Deserialize, Serialize};
use tk_git_types::FileMerger;

use crate::AppError;

/// The plugin API version of this RepoTailor.
pub const API_VERSION: u32 = 1;
/// The custom section that carries a plugin's manifest (JSON).
pub const MANIFEST_SECTION: &str = "rpt-plugin";
/// `<config>/plugins.json`: which plugins are on (version 1).
pub const STATE_FILE: &str = "plugins.json";
/// `<config>/plugins/<id>.wasm`.
pub const PLUGIN_DIR: &str = "plugins";

/// A `differ` or `merger` contribution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginContribution {
    /// Unique within the plugin.
    pub id: String,
    pub title: String,
    /// Path globs (`*.json`, `**/package-lock.json`).
    pub patterns: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PluginContributions {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub differ: Vec<PluginContribution>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merger: Vec<PluginContribution>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub api: u32,
    pub description: String,
    /// SPDX expression of the plugin.
    pub license: String,
    pub enabled: bool,
    /// Ships with the app (cannot be removed, only switched off).
    pub bundled: bool,
    pub contributes: PluginContributions,
    /// Why it does not load (bad module, newer API), plain words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// A differ that can show `path`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DifferChoice {
    pub plugin: String,
    pub differ: String,
    pub title: String,
}

/// Which two versions of a file to compare (`None`: the working file).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructureDiffRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// Repository-relative, leading `/`.
    pub path: String,
    /// `None`: the first differ that claims the path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub differ: Option<DifferChoice>,
}

// The node types are the plugin API's own (`rpt-plugin-sdk`): one definition for host and plugins.
pub use rpt_plugin_sdk::{LineRange, StructureChange, StructureNode};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructureDiff {
    pub path: String,
    pub plugin: String,
    pub differ: String,
    pub nodes: Vec<StructureNode>,
    /// Why the line diff is shown instead (the plugin failed), plain words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback: Option<String>,
}

/// What the app, the CLI and the MCP server call (strand G).
pub trait PluginService: Send + Sync {
    fn list(&self) -> Result<Vec<PluginInfo>, AppError>;
    fn set_enabled(&self, id: &str, enabled: bool) -> Result<Vec<PluginInfo>, AppError>;
    /// Copies the module at `path` into the plugin folder after checking it.
    fn install(&self, path: &Path) -> Result<Vec<PluginInfo>, AppError>;
    /// Moves an installed plugin to the trash folder.
    fn remove(&self, id: &str) -> Result<Vec<PluginInfo>, AppError>;
    fn differs(&self, path: &str) -> Result<Vec<DifferChoice>, AppError>;
    fn diff(
        &self,
        worktree: &Path,
        request: &StructureDiffRequest,
    ) -> Result<StructureDiff, AppError>;
}

static MERGER: RwLock<Option<Arc<dyn FileMerger>>> = RwLock::new(None);

/// Installs the merger of the enabled merger plugins (the desktop app at start, strand G).
pub fn install_merger(merger: Option<Arc<dyn FileMerger>>) {
    *MERGER.write().unwrap_or_else(|e| e.into_inner()) = merger;
}

/// Seam in `crate::git::open`: the file merger every repository is opened with. `None` (Git's
/// line merge for every file) until strand G installs one.
pub fn file_merger() -> Option<Arc<dyn FileMerger>> {
    MERGER.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The plugin folder and what is loaded from it: the [`PluginService`] of the app, the CLI and
/// the MCP server.
pub struct Plugins {
    registry: Arc<Registry>,
}

fn plugin_error(e: tk_plugin_host::PluginError) -> AppError {
    use tk_plugin_host::PluginError as E;
    match e {
        E::NotFound(m) => AppError::not_found(format!("plugin {m} is not installed")),
        E::Io(m) => AppError::Io { message: m },
        other => AppError::invalid(other.to_string()),
    }
}

/// Largest module accepted (the plugins here are a few hundred KiB).
const MAX_MODULE: u64 = 32 * 1024 * 1024;

impl Plugins {
    /// Opens `<config_dir>/plugins/` and `<config_dir>/plugins.json` with the bundled plugins.
    /// A damaged or newer state file is an error (and is left as it is).
    pub fn open(config_dir: &Path) -> Result<Self, AppError> {
        Ok(Self {
            registry: Registry::open(
                config_dir.join(PLUGIN_DIR),
                config_dir.join(STATE_FILE),
                rpt_plugins::bundled::modules(),
            )
            .map_err(plugin_error)?,
        })
    }

    pub fn registry(&self) -> Arc<Registry> {
        self.registry.clone()
    }

    /// Makes the merger plugins the file merger of every repository opened from now on.
    pub fn install_merger(&self) {
        install_merger(Some(self.registry.file_merger()));
    }

    /// The hints plugins left since the last call (a plugin that failed, a lock file to
    /// regenerate), in plain words.
    pub fn take_notices(&self) -> Vec<String> {
        self.registry.take_notices()
    }

    fn infos(&self) -> Vec<PluginInfo> {
        self.registry
            .entries()
            .into_iter()
            .map(|e| {
                let contribution = |c: &rpt_plugin_sdk::Contribution| PluginContribution {
                    id: c.id.clone(),
                    title: c.title.clone(),
                    patterns: c.patterns.clone(),
                };
                PluginInfo {
                    id: e.manifest.id.clone(),
                    name: e.manifest.name.clone(),
                    version: e.manifest.version.clone(),
                    api: e.manifest.api,
                    description: e.manifest.description.clone(),
                    license: e.manifest.license.clone(),
                    enabled: e.enabled,
                    bundled: e.bundled,
                    contributes: PluginContributions {
                        differ: e
                            .manifest
                            .contributes
                            .differ
                            .iter()
                            .map(contribution)
                            .collect(),
                        merger: e
                            .manifest
                            .contributes
                            .merger
                            .iter()
                            .map(contribution)
                            .collect(),
                    },
                    problem: e.problem,
                }
            })
            .collect()
    }
}

/// One side of a structure diff.
enum Side {
    Absent,
    Text(String),
    /// Binary, too large or an LFS pointer: no structure to show.
    NotText(&'static str),
}

fn read_side(worktree: &Path, rev: Option<&str>, path: &str) -> Result<Side, AppError> {
    if rev.is_none() && !worktree.join(path.trim_start_matches('/')).exists() {
        return Ok(Side::Absent);
    }
    match crate::git::read::blob(worktree, rev, path) {
        Ok(blob) => Ok(match blob.text {
            Some(text) if !blob.lfs_pointer => Side::Text(text),
            _ if blob.lfs_pointer => Side::NotText("the file is a Git LFS pointer"),
            _ if blob.truncated => Side::NotText("the file is too large to compare"),
            _ => Side::NotText("the file is not text"),
        }),
        // The file does not exist at `rev`: a new or deleted file, not an error.
        Err(AppError::Git { message }) if message.contains("does not exist at") => Ok(Side::Absent),
        Err(e) => Err(e),
    }
}

impl PluginService for Plugins {
    fn list(&self) -> Result<Vec<PluginInfo>, AppError> {
        Ok(self.infos())
    }

    fn set_enabled(&self, id: &str, enabled: bool) -> Result<Vec<PluginInfo>, AppError> {
        self.registry
            .set_enabled(id, enabled)
            .map_err(plugin_error)?;
        Ok(self.infos())
    }

    fn install(&self, path: &Path) -> Result<Vec<PluginInfo>, AppError> {
        let meta = std::fs::metadata(path).map_err(|e| AppError::Io {
            message: format!("cannot read {}: {e}", path.display()),
        })?;
        if meta.len() > MAX_MODULE {
            return Err(AppError::invalid("the module is too large for a plugin"));
        }
        let wasm = std::fs::read(path).map_err(|e| AppError::Io {
            message: format!("cannot read {}: {e}", path.display()),
        })?;
        self.registry.install(&wasm).map_err(plugin_error)?;
        Ok(self.infos())
    }

    fn remove(&self, id: &str) -> Result<Vec<PluginInfo>, AppError> {
        self.registry.remove(id).map_err(plugin_error)?;
        Ok(self.infos())
    }

    fn differs(&self, path: &str) -> Result<Vec<DifferChoice>, AppError> {
        Ok(self
            .registry
            .differs(path)
            .into_iter()
            .map(|d| DifferChoice {
                plugin: d.plugin,
                differ: d.differ.id,
                title: d.differ.title,
            })
            .collect())
    }

    fn diff(
        &self,
        worktree: &Path,
        request: &StructureDiffRequest,
    ) -> Result<StructureDiff, AppError> {
        let choice = match &request.differ {
            Some(c) => c.clone(),
            None => self
                .differs(&request.path)?
                .into_iter()
                .next()
                .ok_or_else(|| AppError::invalid(format!("no plugin shows {}", request.path)))?,
        };
        let done = |nodes: Vec<StructureNode>, fallback: Option<String>| StructureDiff {
            path: request.path.clone(),
            plugin: choice.plugin.clone(),
            differ: choice.differ.clone(),
            nodes,
            fallback,
        };
        let (from, to) = (
            read_side(worktree, request.from.as_deref(), &request.path)?,
            read_side(worktree, request.to.as_deref(), &request.path)?,
        );
        fn text(s: &Side) -> Result<Option<&str>, String> {
            match s {
                Side::Text(t) => Ok(Some(t.as_str())),
                Side::Absent => Ok(None),
                Side::NotText(why) => Err((*why).to_owned()),
            }
        }
        let (old, new) = match (text(&from), text(&to)) {
            (Ok(o), Ok(n)) => (o, n),
            (Err(why), _) | (_, Err(why)) => return Ok(done(Vec::new(), Some(why))),
        };
        Ok(
            match self
                .registry
                .diff(&choice.plugin, &choice.differ, &request.path, old, new)
            {
                DiffOutcome::Nodes { nodes, .. } => done(nodes, None),
                DiffOutcome::Fallback { reason, .. } => done(Vec::new(), Some(reason)),
            },
        )
    }
}

/// The path of the plugin folder under a config folder.
pub fn plugin_dir(config_dir: &Path) -> PathBuf {
    config_dir.join(PLUGIN_DIR)
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! WASM plugins: structure diff and mergers (wave 3, strand G; interface).
//!
//! Plugins are WebAssembly modules run by the kit's `tk-plugin-host` (wasmi, fuel, memory limit,
//! a fresh instance per call; tailor-kit `w3/plugin-host`). GitTailor's plugin API v1
//! (`crates/gt-plugins/API.md`, strand G) has two contributions: a `differ` (old and new bytes
//! of a file → a [`StructureDiff`]) and a `merger` (base, ours, theirs → merged bytes or
//! conflicts), each for path patterns. Mergers reach every merge through the kit's `FileMerger`
//! (seam N1): `crate::git::open` sets [`file_merger`]. A plugin that fails, runs out of fuel or
//! time falls back to the line diff or line merge with a hint. v1 plugins have no network, no
//! files and no storage. Installed plugins live in `<config>/plugins/`, the bundled ones
//! (`structure`, `lockfile`) ship with the app and are on by default.

use std::path::Path;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};
use tk_git_types::FileMerger;

use crate::AppError;

/// The plugin API version of this GitTailor.
pub const API_VERSION: u32 = 1;
/// The custom section that carries a plugin's manifest (JSON).
pub const MANIFEST_SECTION: &str = "gt-plugin";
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StructureChange {
    Unchanged,
    Added,
    Removed,
    Changed,
    Moved,
    /// Only whitespace or layout changed.
    Reformatted,
}

/// 1-based, inclusive line range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineRange {
    pub start: u32,
    pub end: u32,
}

/// One node of a structure diff (a key, an element, a row, a function).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructureNode {
    pub change: StructureChange,
    /// What the user reads (`dependencies.serde`, `fn parse`, `row 12`).
    pub label: String,
    /// The node's address in the document (JSON pointer, XPath, symbol path).
    pub address: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old: Option<LineRange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new: Option<LineRange>,
    /// Short values before and after (leaves only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<StructureNode>,
}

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

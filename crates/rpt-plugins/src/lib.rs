// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The RepoTailor plugin host (wave 3, strand G): WebAssembly plugins with `differ` and
//! `merger` contributions (API v1, `API.md`) on the kit's `tk-plugin-host`.
//!
//! A [`Registry`] owns the plugin folder (bundled modules, installed `.wasm` files, which are
//! on) and answers three questions: what is installed ([`Registry::entries`]), which differ
//! shows a path and what it shows ([`Registry::differs`], [`Registry::diff`]), and the
//! [`FileMerger`] of the enabled merger plugins ([`Registry::file_merger`]). A plugin that
//! crashes, runs out of fuel or answers garbage never breaks the caller: the diff falls back
//! to lines ([`DiffOutcome::Fallback`]), the merge to Git's line merge, and the reason is
//! kept for the user ([`Registry::take_notices`]).

pub mod bundled;
mod glob;
mod merger;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use rpt_plugin_sdk::{
    API_VERSION, Call, Contribution, DiffReply, MANIFEST_SECTION, Manifest, MergeReply, Reply,
    StructureNode,
};
use serde::Deserialize;
use tk_git_types::FileMerger;
use tk_plugin_host::runtime::NoHostCalls;
use tk_plugin_host::{Abi, Limits, Plugin, PluginDir, PluginError, PluginManifest};

pub use glob::matches as glob_matches;
pub use merger::PluginMerger;

/// The ABI names of RepoTailor plugins.
pub const ABI: Abi = Abi {
    manifest_section: MANIFEST_SECTION,
    alloc: "rpt_alloc",
    dealloc: "rpt_dealloc",
    call: "rpt_call",
    host_module: "rpt",
    host_function: "host",
};

/// What a single plugin call may use. Fuel is the time limit (deterministic).
pub const LIMITS: Limits = Limits {
    fuel: 4_000_000_000,
    memory: 256 * 1024 * 1024,
};

/// The manifest of the SDK as the kit's host reads it.
#[derive(Debug, Clone, Deserialize)]
#[serde(transparent)]
pub struct RptManifest(pub Manifest);

impl PluginManifest for RptManifest {
    fn id(&self) -> &str {
        &self.0.id
    }
    fn name(&self) -> &str {
        &self.0.name
    }
    fn version(&self) -> &str {
        &self.0.version
    }
    fn api(&self) -> u32 {
        self.0.api
    }
    fn network(&self) -> &[String] {
        &self.0.permissions.network
    }
    fn check(&self) -> Result<(), String> {
        if !self.0.permissions.network.is_empty() {
            return Err("API v1 plugins cannot ask for network access".into());
        }
        let mut ids = std::collections::BTreeSet::new();
        for c in self
            .0
            .contributes
            .differ
            .iter()
            .chain(&self.0.contributes.merger)
        {
            if c.id.is_empty() || c.patterns.is_empty() {
                return Err(format!("contribution {:?} has no id or no patterns", c.id));
            }
        }
        for c in &self.0.contributes.differ {
            if !ids.insert(("differ", c.id.as_str())) {
                return Err(format!("differ id {:?} is used twice", c.id));
            }
        }
        for c in &self.0.contributes.merger {
            if !ids.insert(("merger", c.id.as_str())) {
                return Err(format!("merger id {:?} is used twice", c.id));
            }
        }
        Ok(())
    }
}

type P = Plugin<RptManifest>;

/// One plugin as the user sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub manifest: Manifest,
    pub enabled: bool,
    pub bundled: bool,
    /// Why it does not load, in plain words.
    pub problem: Option<String>,
}

/// A differ that claims a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Differ {
    pub plugin: String,
    pub differ: Contribution,
}

/// What a diff request ends in.
#[derive(Debug, Clone, PartialEq)]
pub enum DiffOutcome {
    Nodes {
        plugin: String,
        differ: String,
        nodes: Vec<StructureNode>,
    },
    /// The plugin failed: show the line diff, with this in plain words.
    Fallback {
        plugin: String,
        differ: String,
        reason: String,
    },
}

struct Loaded {
    plugins: Vec<P>,
    failed: Vec<(String, PluginError)>,
}

/// The plugin folder and what is loaded from it.
pub struct Registry {
    dir: PluginDir,
    loaded: RwLock<Loaded>,
    notices: Mutex<Vec<String>>,
    limits: Limits,
}

fn problem(e: &PluginError) -> String {
    match e {
        PluginError::Invalid(m) => format!("The module is not a valid plugin: {m}."),
        PluginError::ApiVersion { needs, runs } => {
            format!("It needs plugin API {needs}; this RepoTailor runs API {runs}.")
        }
        other => other.to_string(),
    }
}

impl Registry {
    /// `dir`: `<config>/plugins`; `state_file`: `<config>/plugins.json`; `bundled`: the modules
    /// that ship with the app.
    pub fn open(
        dir: impl Into<PathBuf>,
        state_file: impl Into<PathBuf>,
        bundled: Vec<Vec<u8>>,
    ) -> Result<Arc<Self>, PluginError> {
        let dir = PluginDir::new(dir, ABI, API_VERSION)
            .with_state_file(state_file)
            .with_bundled(bundled);
        let registry = Arc::new(Self {
            dir,
            loaded: RwLock::new(Loaded {
                plugins: Vec::new(),
                failed: Vec::new(),
            }),
            notices: Mutex::new(Vec::new()),
            limits: LIMITS,
        });
        registry.reload()?;
        Ok(registry)
    }

    /// Replaces the limits (tests use small ones).
    pub fn with_limits(self: Arc<Self>, limits: Limits) -> Arc<Self> {
        match Arc::try_unwrap(self) {
            Ok(mut r) => {
                r.limits = limits;
                Arc::new(r)
            }
            Err(shared) => shared,
        }
    }

    /// Reads the folder again.
    pub fn reload(&self) -> Result<(), PluginError> {
        let (plugins, failed) = self.dir.load::<RptManifest>()?;
        *self.loaded.write().unwrap_or_else(|e| e.into_inner()) = Loaded { plugins, failed };
        Ok(())
    }

    pub fn entries(&self) -> Vec<Entry> {
        let loaded = self.loaded.read().unwrap_or_else(|e| e.into_inner());
        let mut out: Vec<Entry> = loaded
            .plugins
            .iter()
            .map(|p| Entry {
                manifest: p.manifest.0.clone(),
                enabled: p.enabled,
                bundled: p.bundled,
                problem: None,
            })
            .collect();
        for (id, e) in &loaded.failed {
            out.push(Entry {
                manifest: Manifest {
                    id: id.clone(),
                    name: id.clone(),
                    version: String::new(),
                    api: 0,
                    description: String::new(),
                    license: String::new(),
                    permissions: Default::default(),
                    contributes: Default::default(),
                },
                enabled: false,
                bundled: false,
                problem: Some(problem(e)),
            });
        }
        out
    }

    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<(), PluginError> {
        self.dir.set_enabled::<RptManifest>(id, enabled)?;
        self.reload()
    }

    /// Checks and installs the module `wasm` (an update keeps the place and the on/off state).
    pub fn install(&self, wasm: &[u8]) -> Result<Manifest, PluginError> {
        let plugin = self.dir.install::<RptManifest>(wasm)?;
        self.reload()?;
        Ok(plugin.manifest.0)
    }

    /// Removes an installed plugin; its module goes to `<plugins>/trash/` first.
    pub fn remove(&self, id: &str) -> Result<(), PluginError> {
        if let Some(bytes) = self.dir.module_bytes(id) {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let trash = self.dir.path().join("trash");
            std::fs::create_dir_all(&trash).map_err(|e| PluginError::Io(e.to_string()))?;
            std::fs::write(trash.join(format!("{id}-{stamp}.wasm")), bytes)
                .map_err(|e| PluginError::Io(e.to_string()))?;
        }
        self.dir.remove(id)?;
        self.reload()
    }

    /// Checks a module without installing it.
    pub fn inspect(&self, wasm: &[u8]) -> Result<Manifest, PluginError> {
        Ok(self.dir.inspect::<RptManifest>(wasm)?.0)
    }

    /// The enabled differs that claim `path`, bundled first.
    pub fn differs(&self, path: &str) -> Vec<Differ> {
        let loaded = self.loaded.read().unwrap_or_else(|e| e.into_inner());
        let mut out = Vec::new();
        for p in loaded.plugins.iter().filter(|p| p.enabled) {
            for d in &p.manifest.0.contributes.differ {
                if d.patterns.iter().any(|g| glob::matches(g, path)) {
                    out.push(Differ {
                        plugin: p.id().to_owned(),
                        differ: d.clone(),
                    });
                }
            }
        }
        out
    }

    fn plugin(&self, id: &str) -> Option<P> {
        let loaded = self.loaded.read().unwrap_or_else(|e| e.into_inner());
        loaded
            .plugins
            .iter()
            .find(|p| p.id() == id && p.enabled)
            .cloned()
    }

    fn run<T: serde::de::DeserializeOwned>(&self, plugin: &P, call: &Call) -> Result<T, String> {
        let input = serde_json::to_vec(call).map_err(|e| e.to_string())?;
        let out = plugin
            .call(self.limits, &input, &NoHostCalls)
            .map_err(|e| e.to_string())?;
        let reply: Reply<T> = serde_json::from_slice(&out.reply)
            .map_err(|e| format!("the plugin answered something that is not a reply: {e}"))?;
        match (reply.ok, reply.error) {
            (Some(ok), _) => Ok(ok),
            (None, Some(e)) => Err(e),
            (None, None) => Err("the plugin answered nothing".into()),
        }
    }

    /// Compares two versions of `path` with the differ `differ` of `plugin`.
    pub fn diff(
        &self,
        plugin: &str,
        differ: &str,
        path: &str,
        old: Option<&str>,
        new: Option<&str>,
    ) -> DiffOutcome {
        let fallback = |reason: String| {
            self.notice(format!("{plugin}: {reason}"));
            DiffOutcome::Fallback {
                plugin: plugin.to_owned(),
                differ: differ.to_owned(),
                reason,
            }
        };
        let Some(p) = self.plugin(plugin) else {
            return fallback("the plugin is not installed or switched off".into());
        };
        if !p
            .manifest
            .0
            .contributes
            .differ
            .iter()
            .any(|d| d.id == differ)
        {
            return fallback(format!("the plugin has no differ {differ}"));
        }
        let call = Call::Diff {
            differ: differ.to_owned(),
            path: path.to_owned(),
            old: old.map(str::to_owned),
            new: new.map(str::to_owned),
        };
        match self.run::<DiffReply>(&p, &call) {
            Ok(r) => DiffOutcome::Nodes {
                plugin: plugin.to_owned(),
                differ: differ.to_owned(),
                nodes: r.nodes,
            },
            Err(e) => fallback(e),
        }
    }

    pub(crate) fn merge_file(
        &self,
        path: &str,
        base: Option<&str>,
        ours: &str,
        theirs: &str,
    ) -> Option<MergeReply> {
        let (plugin, merger) = {
            let loaded = self.loaded.read().unwrap_or_else(|e| e.into_inner());
            loaded.plugins.iter().filter(|p| p.enabled).find_map(|p| {
                p.manifest.0.contributes.merger.iter().find_map(|m| {
                    m.patterns
                        .iter()
                        .any(|g| glob::matches(g, path))
                        .then(|| (p.clone(), m.id.clone()))
                })
            })?
        };
        let call = Call::Merge {
            merger,
            path: path.to_owned(),
            base: base.map(str::to_owned),
            ours: ours.to_owned(),
            theirs: theirs.to_owned(),
        };
        match self.run::<MergeReply>(&plugin, &call) {
            Ok(r) => Some(r),
            Err(e) => {
                self.notice(format!(
                    "{}: {e}; {path} is merged line by line.",
                    plugin.id()
                ));
                None
            }
        }
    }

    pub(crate) fn merger_claims(&self, path: &str) -> bool {
        let loaded = self.loaded.read().unwrap_or_else(|e| e.into_inner());
        loaded.plugins.iter().filter(|p| p.enabled).any(|p| {
            p.manifest
                .0
                .contributes
                .merger
                .iter()
                .any(|m| m.patterns.iter().any(|g| glob::matches(g, path)))
        })
    }

    pub(crate) fn notice(&self, text: String) {
        let mut n = self.notices.lock().unwrap_or_else(|e| e.into_inner());
        if n.len() < 100 {
            n.push(text);
        }
    }

    /// The hints plugins left since the last call (a failed plugin, a lock file to regenerate).
    pub fn take_notices(&self) -> Vec<String> {
        std::mem::take(&mut *self.notices.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// The merger of the enabled merger plugins. It reads the registry on every merge, so
    /// switching a plugin on or off needs no new merger.
    pub fn file_merger(self: &Arc<Self>) -> Arc<dyn FileMerger> {
        Arc::new(PluginMerger::new(self.clone()))
    }

    /// The plugin folder.
    pub fn path(&self) -> &Path {
        self.dir.path()
    }
}

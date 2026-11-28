// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The set of open repositories: one tab per repository or worktree (wave 0, strand G2).
//!
//! The repositories stay the truth (product principle 1): the set only remembers *which*
//! working trees are open, in which order, and which one is active. It is app state, stored in
//! the app's own config folder (the shell picks the path), never inside a repository.
//! Finding the working tree of a folder is Git's job (`tk-git`); the set receives finished tabs.

use std::fs;
use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::AppError;
pub use crate::groups::RepoGroup;

/// Version of the stored file. A newer version is refused instead of being overwritten. Version 2
/// (wave 7) adds the repository groups; version 1 files are read as they are (no groups) and
/// written as version 2 with the next change.
pub const REPO_SET_VERSION: u32 = 2;

/// One open repository or worktree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoTab {
    /// Stable on this device: the canonical path of the working tree.
    pub id: String,
    /// Folder name of the working tree, shown on the tab.
    pub name: String,
    /// For display only (the path, possibly shortened with `~`).
    pub location: String,
    /// The working tree is a linked worktree (`.git` is a file) or a submodule's checkout.
    #[serde(default)]
    pub linked: bool,
}

/// Open tabs in order, and the active one. Invariant: `active` is `None` exactly when `tabs`
/// is empty, and otherwise names one of the tabs. `groups` (wave 7, strand B) are named lists of
/// repositories, open or not; they are left out of the JSON while there are none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoSet {
    pub tabs: Vec<RepoTab>,
    pub active: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<RepoGroup>,
}

/// The stored form of [`RepoSet`].
#[derive(Debug, Serialize, Deserialize)]
struct RepoSetFile {
    version: u32,
    #[serde(flatten)]
    set: RepoSet,
}

impl RepoSet {
    /// The active tab, if any.
    pub fn active_tab(&self) -> Option<&RepoTab> {
        let id = self.active.as_deref()?;
        self.tabs.iter().find(|t| t.id == id)
    }

    fn index(&self, id: &str) -> Result<usize, AppError> {
        self.tabs
            .iter()
            .position(|t| t.id == id)
            .ok_or_else(|| AppError::not_found(format!("repository tab {id}")))
    }

    /// Opens a tab and makes it active. A repository that is already open is not added twice:
    /// its tab becomes active and takes the new name and location.
    pub fn open(&mut self, tab: RepoTab) {
        let id = tab.id.clone();
        match self.tabs.iter_mut().find(|t| t.id == id) {
            Some(existing) => *existing = tab,
            None => self.tabs.push(tab),
        }
        self.active = Some(id);
    }

    /// Makes an open tab active.
    pub fn activate(&mut self, id: &str) -> Result<(), AppError> {
        self.index(id)?;
        self.active = Some(id.to_owned());
        Ok(())
    }

    /// Closes a tab. Closing the active tab activates its right neighbour, else its left one,
    /// like browser tabs.
    pub fn close(&mut self, id: &str) -> Result<(), AppError> {
        let i = self.index(id)?;
        self.tabs.remove(i);
        if self.active.as_deref() == Some(id) {
            let next = self
                .tabs
                .get(i)
                .or_else(|| i.checked_sub(1).and_then(|j| self.tabs.get(j)));
            self.active = next.map(|t| t.id.clone());
        }
        Ok(())
    }

    /// Moves a tab to `to` (clamped to the end); the active tab stays active.
    pub fn reorder(&mut self, id: &str, to: usize) -> Result<(), AppError> {
        let from = self.index(id)?;
        let tab = self.tabs.remove(from);
        let to = to.min(self.tabs.len());
        self.tabs.insert(to, tab);
        Ok(())
    }

    /// Reads the set. A missing file is an empty set (first start); a damaged file or one of a
    /// newer version is an error, so it is never silently replaced.
    pub fn load(path: &Path) -> Result<Self, AppError> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
        };
        let file: RepoSetFile = serde_json::from_str(&text)
            .map_err(|e| AppError::invalid(format!("{}: {e}", path.display())))?;
        if file.version > REPO_SET_VERSION {
            return Err(AppError::invalid(format!(
                "{}: version {} is newer than this app ({REPO_SET_VERSION})",
                path.display(),
                file.version
            )));
        }
        let mut set = file.set;
        set.repair();
        Ok(set)
    }

    /// Writes the set atomically (temporary file next to it, then rename), so a crash never
    /// leaves half a file.
    pub fn save(&self, path: &Path) -> Result<(), AppError> {
        let file = RepoSetFile {
            version: REPO_SET_VERSION,
            set: self.clone(),
        };
        let json =
            serde_json::to_string_pretty(&file).map_err(|e| AppError::invalid(e.to_string()))?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(json.as_bytes())?;
            f.sync_all()?;
        }
        fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Restores the invariant after reading a file written by hand or by an older version:
    /// duplicate tabs are dropped (first one wins), an unknown active tab falls back to the first.
    fn repair(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.tabs.retain(|t| seen.insert(t.id.clone()));
        if self.active_tab().is_none() {
            self.active = self.tabs.first().map(|t| t.id.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: &str) -> RepoTab {
        RepoTab {
            id: format!("/r/{id}"),
            name: id.into(),
            location: format!("~/{id}"),
            linked: false,
        }
    }

    fn ids(set: &RepoSet) -> Vec<&str> {
        set.tabs.iter().map(|t| t.name.as_str()).collect()
    }

    fn active(set: &RepoSet) -> Option<&str> {
        set.active_tab().map(|t| t.name.as_str())
    }

    fn abc() -> RepoSet {
        let mut set = RepoSet::default();
        for id in ["a", "b", "c"] {
            set.open(tab(id));
        }
        set
    }

    #[test]
    fn open_adds_in_order_and_activates() {
        let set = abc();
        assert_eq!(ids(&set), ["a", "b", "c"]);
        assert_eq!(active(&set), Some("c"));
    }

    #[test]
    fn opening_an_open_repository_activates_it_without_a_second_tab() {
        let mut set = abc();
        set.open(RepoTab {
            location: "~/moved/a".into(),
            ..tab("a")
        });
        assert_eq!(ids(&set), ["a", "b", "c"]);
        assert_eq!(active(&set), Some("a"));
        assert_eq!(set.tabs[0].location, "~/moved/a");
    }

    #[test]
    fn activate_needs_an_open_tab() {
        let mut set = abc();
        set.activate("/r/b").unwrap();
        assert_eq!(active(&set), Some("b"));
        assert!(matches!(
            set.activate("/r/x"),
            Err(AppError::NotFound { .. })
        ));
        assert_eq!(active(&set), Some("b"));
    }

    #[test]
    fn closing_the_active_tab_activates_the_right_then_the_left_neighbour() {
        let mut set = abc();
        set.activate("/r/b").unwrap();
        set.close("/r/b").unwrap();
        assert_eq!(active(&set), Some("c"));
        set.close("/r/c").unwrap();
        assert_eq!(active(&set), Some("a"));
        set.close("/r/a").unwrap();
        assert_eq!(set, RepoSet::default());
    }

    #[test]
    fn closing_another_tab_keeps_the_active_one() {
        let mut set = abc();
        set.close("/r/a").unwrap();
        assert_eq!(ids(&set), ["b", "c"]);
        assert_eq!(active(&set), Some("c"));
        assert!(matches!(set.close("/r/a"), Err(AppError::NotFound { .. })));
    }

    #[test]
    fn reorder_moves_and_clamps() {
        let mut set = abc();
        set.reorder("/r/c", 0).unwrap();
        assert_eq!(ids(&set), ["c", "a", "b"]);
        set.reorder("/r/c", 99).unwrap();
        assert_eq!(ids(&set), ["a", "b", "c"]);
        assert_eq!(active(&set), Some("c"));
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config").join("repositories.json");
        let mut set = abc();
        set.tabs[1].linked = true;
        set.activate("/r/a").unwrap();
        set.save(&path).unwrap();
        assert_eq!(RepoSet::load(&path).unwrap(), set);
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn a_missing_file_is_an_empty_set() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            RepoSet::load(&dir.path().join("none.json")).unwrap(),
            RepoSet::default()
        );
    }

    #[test]
    fn a_damaged_or_newer_file_is_refused_not_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("repositories.json");
        fs::write(&path, "{ not json").unwrap();
        assert!(matches!(
            RepoSet::load(&path),
            Err(AppError::Invalid { .. })
        ));
        fs::write(&path, r#"{ "version": 3, "tabs": [], "active": null }"#).unwrap();
        let err = RepoSet::load(&path).unwrap_err();
        assert!(err.to_string().contains("newer"), "{err}");
    }

    #[test]
    fn a_version_1_file_reads_without_groups_and_is_written_as_version_2() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("repositories.json");
        let a = serde_json::to_value(tab("a")).unwrap();
        let text = serde_json::json!({ "version": 1, "tabs": [a], "active": "/r/a" });
        fs::write(&path, text.to_string()).unwrap();
        let set = RepoSet::load(&path).unwrap();
        assert!(set.groups.is_empty());
        set.save(&path).unwrap();
        let written: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(written["version"], 2);
    }

    #[test]
    fn load_repairs_duplicates_and_an_unknown_active_tab() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("repositories.json");
        let a = serde_json::to_value(tab("a")).unwrap();
        let b = serde_json::to_value(tab("b")).unwrap();
        let text = serde_json::json!({ "version": 1, "tabs": [a, b, a], "active": "/r/gone" });
        fs::write(&path, text.to_string()).unwrap();
        let set = RepoSet::load(&path).unwrap();
        assert_eq!(ids(&set), ["a", "b"]);
        assert_eq!(active(&set), Some("a"));
    }
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Repository tabs of the desktop app (wave 0, strand G2): [`rpt_app::RepoSet`] in a file of the
//! app's config folder. Every change is written before it is answered; a failed write leaves the
//! set as it was, so the UI never shows tabs that would be gone after a restart.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rpt_app::{AppError, RepoSet, find_worktree};

/// File name of the set in the config folder.
pub const FILE: &str = "repositories.json";

/// The tabs, managed as Tauri state.
pub struct Tabs {
    set: Mutex<RepoSet>,
    file: PathBuf,
    home: Option<PathBuf>,
}

impl Tabs {
    /// Loads the set from `config_dir`. A damaged file is kept untouched: the app starts with
    /// no tabs and refuses to overwrite it until it is repaired or removed.
    pub fn load(config_dir: &Path, home: Option<PathBuf>) -> (Self, Option<AppError>) {
        let file = config_dir.join(FILE);
        let (set, error) = match RepoSet::load(&file) {
            Ok(set) => (set, None),
            Err(e) => (RepoSet::default(), Some(e)),
        };
        let file = if error.is_some() {
            PathBuf::new()
        } else {
            file
        };
        (
            Self {
                set: Mutex::new(set),
                file,
                home,
            },
            error,
        )
    }

    pub fn list(&self) -> RepoSet {
        self.lock().clone()
    }

    /// The working tree of the active tab: what every Git command acts on.
    pub fn active_path(&self) -> Result<PathBuf, AppError> {
        self.lock()
            .active_tab()
            .map(|t| PathBuf::from(&t.id))
            .ok_or_else(|| AppError::not_found("no repository is open"))
    }

    /// Opens the working tree that contains `path`.
    pub fn open(&self, path: &Path) -> Result<RepoSet, AppError> {
        let tab = find_worktree(path, self.home.as_deref())?;
        self.change(|set| {
            set.open(tab);
            Ok(())
        })
    }

    pub fn activate(&self, id: &str) -> Result<RepoSet, AppError> {
        self.change(|set| set.activate(id))
    }

    pub fn close(&self, id: &str) -> Result<RepoSet, AppError> {
        self.change(|set| set.close(id))
    }

    pub fn reorder(&self, id: &str, to: usize) -> Result<RepoSet, AppError> {
        self.change(|set| set.reorder(id, to))
    }

    /// Applies `f` to a copy, writes it, and only then keeps it (wave 7: the group commands of
    /// `groups.rs` change the set through it).
    pub(crate) fn change(
        &self,
        f: impl FnOnce(&mut RepoSet) -> Result<(), AppError>,
    ) -> Result<RepoSet, AppError> {
        let mut guard = self.lock();
        let mut next = guard.clone();
        f(&mut next)?;
        if self.file.as_os_str().is_empty() {
            return Err(AppError::invalid(format!(
                "{FILE} in the config folder could not be read; repair or remove it, then restart"
            )));
        }
        next.save(&self.file)?;
        // The quick switcher's list of recent repositories; best effort, it never blocks a tab.
        if let Some(dir) = self.file.parent() {
            let _ = rpt_app::workspace::record_recent(dir, &next);
        }
        *guard = next.clone();
        Ok(next)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, RepoSet> {
        // A panic while holding the lock cannot leave a half-changed set: changes are made on a
        // copy. So a poisoned lock still holds a consistent value.
        self.set.lock().unwrap_or_else(|p| p.into_inner())
    }
}

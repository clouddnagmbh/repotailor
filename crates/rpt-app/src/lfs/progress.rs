// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The transfer that runs in a repository, for the status bar (`lfs_progress` polls it). In
//! memory only: a transfer that ends leaves nothing behind.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::{LfsDirection, LfsPointer, LfsProgress};

static RUNNING: Mutex<Option<HashMap<PathBuf, LfsProgress>>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut HashMap<PathBuf, LfsProgress>) -> T) -> T {
    let mut guard = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(HashMap::new))
}

/// The transfers of one repository (its common Git dir).
pub struct Progress {
    key: PathBuf,
}

/// Ends the transfer it started when dropped.
pub struct Running<'a> {
    progress: &'a Progress,
}

impl Progress {
    pub fn of(common_dir: &Path) -> Self {
        Self {
            key: common_dir.to_path_buf(),
        }
    }

    pub fn start(&self, direction: LfsDirection, objects: &[LfsPointer]) -> Running<'_> {
        with(|m| {
            m.insert(
                self.key.clone(),
                LfsProgress {
                    direction,
                    files_done: 0,
                    files: objects.len() as u32,
                    bytes_done: 0,
                    bytes: objects.iter().map(|p| p.size).sum(),
                    current: None,
                },
            )
        });
        Running { progress: self }
    }

    pub fn bytes(&self, n: u64) {
        with(|m| {
            if let Some(p) = m.get_mut(&self.key) {
                p.bytes_done = (p.bytes_done + n).min(p.bytes);
            }
        });
    }

    pub fn done(&self, _pointer: &LfsPointer) {
        with(|m| {
            if let Some(p) = m.get_mut(&self.key) {
                p.files_done = (p.files_done + 1).min(p.files);
            }
        });
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        with(|m| m.remove(&self.progress.key));
    }
}

/// The transfer running in the repository with this common Git dir.
pub fn current(common_dir: &Path) -> Option<LfsProgress> {
    with(|m| m.get(common_dir).cloned())
}

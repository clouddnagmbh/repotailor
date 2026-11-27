// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! The repositories at hand (wave 1, strand C). Interface only: per-tab summaries (the kit's
//! `GitRepoSummary`), worktrees, the background fetch and cloning. The open tabs themselves are
//! [`RepoSet`](crate::RepoSet) (wave 0).

use serde::{Deserialize, Serialize};
use tk_git_types::repos::GitRepoSummary;

use crate::{AppError, RepoSet};

/// A working tree of the repository (`git worktree list --porcelain`). Welle 1 lists; creating and
/// removing worktrees is wave 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeInfo {
    /// Canonical path; usable as `tabs_open` argument.
    pub path: String,
    /// `None`: detached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub head: String,
    /// The main working tree (not a linked one).
    pub main: bool,
    pub locked: bool,
    /// The folder is gone (`git worktree prune` would remove the entry).
    pub missing: bool,
}

/// Fetching in the background keeps "behind" current. Per device, in
/// `<config dir>/settings.json` next to `repositories.json` (strand C owns the file).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncSettings {
    pub background_fetch: bool,
    /// Seconds between fetches of the same repository (at least 60).
    pub interval_secs: u32,
}

impl Default for SyncSettings {
    fn default() -> Self {
        Self {
            background_fetch: true,
            interval_secs: 300,
        }
    }
}

/// Clone request of the dialog (SSH or HTTPS URL); the result is a new tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloneRequest {
    pub url: String,
    /// Folder to clone into; absent: the folder picker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Name of the new folder; absent: from the URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

/// The commands behind the tab bar and the sidebar; one method per Tauri command `repos_*`.
pub trait WorkspaceService: Send + Sync {
    /// Branch, ahead/behind and changes of one open tab; cheap, safe to ask for every tab.
    fn summary(&self, id: &str) -> Result<GitRepoSummary, AppError>;
    fn worktrees(&self, id: &str) -> Result<Vec<WorktreeInfo>, AppError>;
    fn sync_settings(&self) -> Result<SyncSettings, AppError>;
    fn set_sync_settings(&self, settings: &SyncSettings) -> Result<SyncSettings, AppError>;
    /// Clones and opens the result as a tab (`None`-like: an unchanged set if the picker is cancelled).
    fn clone_repository(&self, request: &CloneRequest) -> Result<RepoSet, AppError>;
    /// Folder picker, then `git init`, opened as a tab.
    fn init_repository(&self) -> Result<RepoSet, AppError>;
}

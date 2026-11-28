// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Remote versus local, at a glance (wave 8, strand D; interface).
//!
//! The data behind the sync cluster of the context bar and its popover
//! (docs/wellen/welle-8.md, section 7): how far the branch is ahead of and behind its upstream,
//! the commits of both sides, the common base and the files both sides touched (the red ones in
//! the diverged picture). One read (`READ_ONLY`); fetch, pull and push are the existing actions
//! of the `Writer`; the preview of an option is the existing dry run.
//!
//! Rules for the body (strand D):
//! - `ahead` and `behind` equal `git rev-list --left-right --count <branch>...<upstream>`, `base`
//!   equals `git merge-base`. No network: the numbers are those of the last fetch (`fetched_at`).
//! - `incoming` and `outgoing` list at most [`MAX_COMMITS`] commits, newest first; the rest is
//!   `ahead - outgoing.len()` (the window writes "+800").
//! - `touched_both` is empty unless the branch has diverged.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::AppError;

/// The most commits listed on each side.
pub const MAX_COMMITS: usize = 200;

/// A commit in a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitBrief {
    /// Full object id.
    pub id: String,
    pub summary: String,
    pub author: String,
    /// Author time, seconds since the epoch.
    pub unix: i64,
}

/// The state of one branch against its upstream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncOverview {
    /// The branch (the checked-out one unless asked for another); empty while `HEAD` is detached.
    pub branch: String,
    /// The branch it tracks; absent: no upstream ("Publish branch").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// Commits only the upstream has (`↓`), newest first, at most [`MAX_COMMITS`].
    pub incoming: Vec<CommitBrief>,
    /// Commits only the branch has (`↑`), newest first, at most [`MAX_COMMITS`].
    pub outgoing: Vec<CommitBrief>,
    /// The merge base of both sides (full id); absent without upstream or common history.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// Repository-relative paths (leading `/`) changed on both sides since the base.
    pub touched_both: Vec<String>,
    /// When the upstream was last fetched, seconds since the epoch; absent: never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetched_at: Option<i64>,
}

/// What the desktop calls (strand D).
pub trait SyncOverviewService: Send + Sync {
    /// The state of `branch` (`None`: the checked-out one). Reads only.
    fn overview(&self, worktree: &Path, branch: Option<&str>) -> Result<SyncOverview, AppError>;
}

/// The sync overview.
#[derive(Debug, Default, Clone, Copy)]
pub struct SyncOverviews;

impl SyncOverviewService for SyncOverviews {
    fn overview(&self, _worktree: &Path, _branch: Option<&str>) -> Result<SyncOverview, AppError> {
        Err(AppError::coming(8, "D", "The sync overview"))
    }
}

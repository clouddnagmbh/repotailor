// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! The time machine (wave 2, strand A; interface only): snapshots of the working copy (on a
//! timer, before every operation, by hand), one timeline of operations and snapshots, restoring
//! any earlier point, retention. Layout in `crate::oplog` and docs/wellen/welle-2.md.
//!
//! A snapshot is the commit behind [`Snapshot::reference`], parent `HEAD` (none when unborn),
//! tree `files/` (the working files: `HEAD`'s tree with every changed, deleted and untracked,
//! not ignored file as it is on disk; files over [`TimeMachineSettings::max_file_bytes`] stay
//! out and are listed in [`Snapshot::skipped`]), `index/` (the index, stage 0), `refs` (the ref
//! state) and `snapshot.json` (the [`Snapshot`]). Taking one never changes `.git/index`, the
//! working files or anything outside `refs/gittailor/` and `.git/gittailor/`. Without a change
//! since the last snapshot of the working tree, the timer takes none.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::AppError;
use crate::dryrun::DryRun;
use crate::oplog::{Operation, OperationResult, Recovery, RecoveryChoice};

/// In the tree of a snapshot commit: the [`Snapshot`] as JSON.
pub const SNAPSHOT_FILE: &str = "snapshot.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SnapshotReason {
    /// Every few minutes ([`TimeMachineSettings::interval_minutes`]).
    Timer,
    /// Before an operation (always, also with the time machine off: the backup point).
    BeforeAction,
    /// The user asked for one.
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// `<unix>-<n>`, the last part of the ref.
    pub id: String,
    /// Full ref name (`refs/gittailor/snapshots/<worktree>/<id>`).
    pub reference: String,
    /// Unix seconds.
    pub time: i64,
    pub reason: SnapshotReason,
    /// `crate::oplog::worktree_segment` of its working tree.
    pub worktree: String,
    /// The snapshot commit.
    pub commit: String,
    /// The commit `HEAD` pointed to; `None` on an unborn branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    /// The branch `HEAD` was on (short name); `None`: detached or unborn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Files that differ from `HEAD` (repository-relative, leading `/`).
    pub files: Vec<String>,
    /// Files left out because they are larger than the limit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<String>,
    /// For `before-action`: the operation it was taken for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<String>,
}

/// One point of the timeline, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum TimelineEntry {
    Operation(Operation),
    Snapshot(Snapshot),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineQuery {
    /// Only points older than these Unix seconds; `None`: from the newest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<i64>,
    pub limit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelinePage {
    pub entries: Vec<TimelineEntry>,
    /// Older points follow.
    #[serde(default)]
    pub more: bool,
}

/// What to go back to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum RestorePoint {
    /// The working files, index and refs of a snapshot.
    Snapshot { id: String },
    /// The state after an operation, or with `before`, the state before it (its snapshot).
    Operation {
        id: String,
        #[serde(default)]
        before: bool,
    },
}

/// Per repository, in `.git/gittailor/config` (`[timeMachine]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeMachineSettings {
    /// Timer snapshots; snapshots before operations are always taken.
    pub enabled: bool,
    /// At least 1.
    pub interval_minutes: u32,
    /// Retention: older points, their snapshots and backup refs are removed.
    pub keep_days: u32,
    /// Larger files are not kept in snapshots.
    pub max_file_bytes: u64,
}

impl Default for TimeMachineSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            interval_minutes: 5,
            keep_days: 14,
            max_file_bytes: 10 * 1024 * 1024,
        }
    }
}

/// What the app, the CLI and the MCP server call (strand A).
pub trait TimeMachineService: Send + Sync {
    fn timeline(&self, worktree: &Path, query: &TimelineQuery) -> Result<TimelinePage, AppError>;
    /// A snapshot now (reason `manual`), also without changes since the last one.
    fn snapshot(&self, worktree: &Path) -> Result<Snapshot, AppError>;
    /// What restoring `point` would change (reads only).
    fn restore_plan(&self, worktree: &Path, point: &RestorePoint) -> Result<DryRun, AppError>;
    /// Restores `point` as an operation (snapshot before, undoable).
    fn restore(&self, worktree: &Path, point: &RestorePoint) -> Result<OperationResult, AppError>;
    fn settings(&self, worktree: &Path) -> Result<TimeMachineSettings, AppError>;
    fn set_settings(
        &self,
        worktree: &Path,
        settings: &TimeMachineSettings,
    ) -> Result<TimeMachineSettings, AppError>;
    fn recovery(&self, worktree: &Path) -> Result<Option<Recovery>, AppError>;
    fn resolve_recovery(
        &self,
        worktree: &Path,
        choice: RecoveryChoice,
    ) -> Result<Option<OperationResult>, AppError>;
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Switching branches without a stash (wave 2, strand E; interface only).
//!
//! Switching away from a branch with local changes parks them under
//! `crate::oplog::parked_ref(worktree, branch)`, a commit shaped like a `git stash` entry (tree =
//! the working files, parents `HEAD` and a commit of the index), so `git stash show -p <ref>`
//! and `git stash apply <ref>` read it. The target is checked out clean; coming back brings
//! the parked changes back: exactly when the branch has not moved, three-way like
//! `git stash apply` when it has. On a conflict the parked changes stay untouched, the working
//! copy stays clean and the user is told which files. The whole switch is one operation in the
//! operation log with one undo. `[parking] enabled = false` in `.git/gittailor/config` keeps
//! the behaviour of wave 1 (a switch with changes in the way is blocked).
//!
//! The seams in `crate::sync::Writer` call [`adjust_plan`] and [`intercept`]; until strand E
//! lands they change nothing.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tk_git::Repo;
use tk_git_types::actions::{GitAction, GitActionResult, GitPlan};

use crate::AppError;
use crate::oplog::OperationResult;
use crate::sync::Writer;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParkedChanges {
    /// Short branch name.
    pub branch: String,
    /// `crate::oplog::worktree_segment` of its working tree.
    pub worktree: String,
    /// Full ref name.
    pub reference: String,
    /// The stash-shaped commit.
    pub commit: String,
    /// The branch's commit when it was parked.
    pub base: String,
    /// Unix seconds.
    pub time: i64,
    /// Parked files (repository-relative, leading `/`).
    pub files: Vec<String>,
    /// The branch no longer exists (the parked changes can still be brought back).
    #[serde(default)]
    pub orphaned: bool,
}

/// Per repository, in `.git/gittailor/config` (`[parking]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParkingSettings {
    pub enabled: bool,
}

impl Default for ParkingSettings {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwitchOutcome {
    pub result: OperationResult,
    /// What was parked on the branch left behind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parked: Option<ParkedChanges>,
    /// What was brought back on the target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restored: Option<ParkedChanges>,
    /// Bringing back would conflict in these files: the parked changes stay parked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<String>,
}

/// What the app, the CLI and the MCP server call (strand E).
pub trait ParkingService: Send + Sync {
    fn parked(&self, worktree: &Path) -> Result<Vec<ParkedChanges>, AppError>;
    /// Switches to `target` (as the kit's `switch`), parking and bringing back as above.
    fn switch(&self, worktree: &Path, target: &str) -> Result<SwitchOutcome, AppError>;
    /// Brings the changes parked for `branch` back into the working copy now.
    fn unpark(&self, worktree: &Path, branch: &str) -> Result<OperationResult, AppError>;
    /// Removes the parked changes of `branch`, after a snapshot that keeps them.
    fn drop_parked(&self, worktree: &Path, branch: &str) -> Result<Vec<ParkedChanges>, AppError>;
    fn settings(&self, worktree: &Path) -> Result<ParkingSettings, AppError>;
    fn set_settings(
        &self,
        worktree: &Path,
        settings: &ParkingSettings,
    ) -> Result<ParkingSettings, AppError>;
}

/// Seam in `Writer::plan`: turns the kit's plan of a `switch` blocked by local changes into one
/// that parks them (strand E). Until then: unchanged.
pub fn adjust_plan(_repo: &Repo, _action: &GitAction, _plan: &mut GitPlan) -> Result<(), AppError> {
    Ok(())
}

/// Seam in `Writer::apply`: runs a `switch` with parking and answers `Some`, or `None` to let
/// the writer run the action itself (strand E; it calls `Writer::apply_unhooked`, never
/// `Writer::apply`). Until then: `None`.
pub fn intercept(
    _writer: &Writer<'_>,
    _worktree: &Path,
    _action: &GitAction,
) -> Result<Option<GitActionResult>, AppError> {
    Ok(None)
}

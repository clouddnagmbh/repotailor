// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! The branch list of the quick switcher (wave 8, strand B; interface).
//!
//! One read: every local branch and every remote branch without a local counterpart, with what the
//! switcher shows in a row (docs/wellen/welle-8.md, section 5): ahead/behind against the upstream,
//! the parked-changes dot, when the branch was last used and who made its last commit. It only
//! reads (`READ_ONLY`); switching and creating a branch are the existing `git_*` actions of the
//! `Writer`, with plan, backup ref and undo.
//!
//! Rules for the body (strand B):
//! - Everything is computed locally from refs, the reflog of `HEAD` and the object store; no
//!   network. Ahead/behind equals `git rev-list --left-right --count <branch>...<upstream>`.
//! - `last_used` is the newest time `HEAD` was moved to the branch (reflog), `None` if never.
//! - `parked` is the number of files in the parked changes of the branch (wave 2), `None` if none.
//! - The order is the one of the switcher without input: the previous branch, the ten most
//!   recently used, local branches by last commit time, remote branches. The Rust side only
//!   sorts by that rule; filtering stays in the window (budget `branch_switcher`).

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::AppError;

/// Where a branch lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BranchKind {
    Local,
    /// A remote-tracking branch without a local branch of the same name; switching to it creates
    /// the tracking branch in one step.
    Remote,
}

/// The newest commit of a branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastCommit {
    /// Author time, seconds since the epoch.
    pub unix: i64,
    pub author: String,
}

/// One row of the branch switcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchOverview {
    /// Short name (`feature/x`, `origin/feature/x` for a remote branch).
    pub name: String,
    pub kind: BranchKind,
    /// The branch it tracks (`origin/main`), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    /// Commits the branch has that the upstream lacks (0 without upstream).
    pub ahead: u32,
    /// Commits the upstream has that the branch lacks.
    pub behind: u32,
    /// Files in the parked changes of this branch (wave 2); absent: nothing parked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parked: Option<u32>,
    /// When `HEAD` was last moved to this branch, seconds since the epoch; absent: never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used: Option<i64>,
    pub last_commit: LastCommit,
    /// This is the checked-out branch.
    pub current: bool,
}

/// What the desktop calls (strand B).
pub trait BranchesService: Send + Sync {
    /// All rows of the switcher, in the order of the rule above. Reads only.
    fn list(&self, worktree: &Path) -> Result<Vec<BranchOverview>, AppError>;
}

/// The branch list.
#[derive(Debug, Default, Clone, Copy)]
pub struct Branches;

impl BranchesService for Branches {
    fn list(&self, _worktree: &Path) -> Result<Vec<BranchOverview>, AppError> {
        Err(AppError::coming(8, "B", "The branch list"))
    }
}

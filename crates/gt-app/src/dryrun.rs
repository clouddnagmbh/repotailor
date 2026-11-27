// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Dry runs (wave 2, strand C; interface only): run an action in memory, show the resulting
//! graph and diff, then accept or discard it.
//!
//! A dry run computes the action's objects in an in-memory object store (the kit's
//! `Repo::dry_run`, gix object memory): nothing in `.git` and nothing in the working tree
//! changes, also not after discarding. Accepting writes exactly those objects and moves the refs
//! to the previewed ids (backup ref, journal entry, operation log), so the result is the
//! preview byte for byte; when the repository moved since, accepting is refused and a new dry
//! run is offered. At most 8 dry runs per repository are kept in memory, dropped after 10
//! minutes or when another tab becomes active. The time machine's restore preview and the
//! secret rescue preview use the same type.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tk_git_types::GitDiff;
use tk_git_types::actions::{GitAction, GitBlock, GitPlan, GitRefMove};
use tk_git_types::graph::{GitChangedFile, GitGraphPage};

use crate::AppError;
use crate::oplog::OperationResult;

/// The preview of an action, a restore or a rescue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DryRun {
    /// Handle for `accept`, `discard` and `file_diff`; empty for previews that are not kept
    /// (restore, rescue: they are applied by their own command).
    pub id: String,
    /// What it would do, plain words.
    pub summary: String,
    /// The kit's plan when the preview is of a `GitAction`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<GitPlan>,
    /// Ref moves with the real ids of the result.
    pub refs: Vec<GitRefMove>,
    /// The graph as it would be: the commits around the moved refs, refs as afterwards (the
    /// kit's graph view draws it).
    pub graph: GitGraphPage,
    /// Commits no ref reaches afterwards (the backup ref keeps them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_behind: Vec<String>,
    /// Working files from now to the result.
    pub files: Vec<GitChangedFile>,
    /// Files that would conflict (repository-relative, leading `/`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// Why it cannot be accepted now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked: Option<GitBlock>,
    /// Accepting reproduces the preview exactly (same commit ids); `false` when the action has
    /// to run again (a merge with conflicts, a network action).
    pub exact: bool,
}

/// What the app, the CLI and the MCP server call (strand C).
pub trait DryRunService: Send + Sync {
    fn run(&self, worktree: &Path, action: &GitAction) -> Result<DryRun, AppError>;
    /// The diff of one file of the preview (from the working file to the result).
    fn file_diff(&self, worktree: &Path, id: &str, path: &str) -> Result<GitDiff, AppError>;
    fn accept(&self, worktree: &Path, id: &str) -> Result<OperationResult, AppError>;
    /// Forgets the dry run (memory only).
    fn discard(&self, worktree: &Path, id: &str) -> Result<(), AppError>;
}

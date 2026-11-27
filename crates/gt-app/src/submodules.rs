// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Submodules, sparse checkout and linked worktrees (wave 3, strand D; interface).
//!
//! Everything is Git's own format (principle 1): `.gitmodules`, gitlinks in the index,
//! `.git/modules/<name>` for the submodules' repositories, `.git/info/sparse-checkout` with
//! `core.sparseCheckout`/`core.sparseCheckoutCone`, `.git/worktrees/<name>`. Results equal those
//! of `git submodule update --init --recursive`, `git sparse-checkout set --cone` and
//! `git worktree add/remove` (compared in the tests). Every change is one operation with a
//! snapshot before it; a submodule or worktree with local changes in the way is never
//! overwritten. A submodule opens as a tab of its own (`tabs_open` on its path).

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::AppError;
use crate::oplog::OperationResult;
use crate::workspace::WorktreeInfo;

/// The operation-log tags.
pub const ACTION_UPDATE: &str = "submodule-update";
pub const ACTION_ADD: &str = "submodule-add";
pub const ACTION_REMOVE: &str = "submodule-remove";
pub const ACTION_SPARSE: &str = "sparse-set";
pub const ACTION_WORKTREE_ADD: &str = "worktree-add";
pub const ACTION_WORKTREE_REMOVE: &str = "worktree-remove";

/// A submodule's state, as `git submodule status` and `git status` show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SubmoduleState {
    /// In `.gitmodules`, not cloned or not checked out (`-`).
    Uninitialized,
    /// Checked out at the recorded commit, no local changes.
    Current,
    /// Checked out at another commit (`+`): new commits or behind.
    OtherCommit,
    /// Local changes in its working tree.
    Modified,
    /// A merge conflict on the gitlink (`U`).
    Conflict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmoduleInfo {
    pub name: String,
    /// Repository-relative, leading `/`.
    pub path: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The commit the parent records (index); `None`: not in the index yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recorded: Option<String>,
    /// The commit checked out in the submodule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked_out: Option<String>,
    pub state: SubmoduleState,
    /// Submodules inside it (recursive).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nested: Vec<SubmoduleInfo>,
}

/// `git submodule update [--init] [--recursive] [-- <paths>]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmoduleUpdate {
    /// Repository-relative, leading `/`; empty: all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    #[serde(default)]
    pub init: bool,
    #[serde(default)]
    pub recursive: bool,
}

/// `git submodule add [-b <branch>] <url> <path>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmoduleAdd {
    pub url: String,
    /// Repository-relative, leading `/`.
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

/// The sparse checkout of the working tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SparseCheckout {
    pub enabled: bool,
    /// Cone mode (folders); non-cone patterns are shown, not edited.
    pub cone: bool,
    /// Cone: folders (repository-relative, no leading `/`), as `git sparse-checkout list`.
    pub patterns: Vec<String>,
}

/// `git worktree add [-b <new>] <path> [<branch>]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeAdd {
    /// Absolute folder of the new worktree.
    pub path: String,
    /// The branch to check out there (an existing one), or the start of `new_branch`.
    pub branch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_branch: Option<String>,
}

/// What the app, the CLI and the MCP server call (strand D).
pub trait SubmoduleService: Send + Sync {
    fn list(&self, worktree: &Path) -> Result<Vec<SubmoduleInfo>, AppError>;
    fn update(
        &self,
        worktree: &Path,
        update: &SubmoduleUpdate,
    ) -> Result<OperationResult, AppError>;
    fn add(&self, worktree: &Path, add: &SubmoduleAdd) -> Result<OperationResult, AppError>;
    /// `git submodule deinit` plus `git rm`; its working tree is kept as a snapshot first.
    fn remove(&self, worktree: &Path, path: &str) -> Result<OperationResult, AppError>;
    fn sparse(&self, worktree: &Path) -> Result<SparseCheckout, AppError>;
    fn set_sparse(
        &self,
        worktree: &Path,
        sparse: &SparseCheckout,
    ) -> Result<OperationResult, AppError>;
    fn add_worktree(&self, worktree: &Path, add: &WorktreeAdd) -> Result<WorktreeInfo, AppError>;
    /// Its local changes are kept as a snapshot first; `force` removes one with changes.
    fn remove_worktree(
        &self,
        worktree: &Path,
        name: &str,
        force: bool,
    ) -> Result<Vec<WorktreeInfo>, AppError>;
}

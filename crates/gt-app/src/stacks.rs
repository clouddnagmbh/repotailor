// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Stacked branches (wave 3, strand C; interface).
//!
//! A stack is branches built on each other (`main` ← `feature/api` ← `feature/ui`). Each branch
//! knows its parent and the parent's tip it was last restacked onto (`base`); the commits after
//! `base` are the branch's own. The metadata lives in `.git/gittailor/config` (principle 1,
//! readable with `git config -f .git/gittailor/config --get-regexp '^stack\.'`):
//!
//! ```text
//! [stack "feature/ui"]
//!     parent = feature/api
//!     base = 3f2c…
//! ```
//!
//! Restacking after a change below rebases each branch above onto its parent
//! (`git rebase --onto <parent> <base> <branch>`, the kit's `GitAction::Rebase` with
//! `upstream`), all of it **one** operation with a dry run; pushing a stack force-pushes each
//! branch with a lease (strand B), bottom up, and stops at the first refusal; the PR chain opens
//! missing pull requests with the parent as target.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::AppError;
use crate::dryrun::DryRun;
use crate::oplog::OperationResult;

/// The git-config section of a stacked branch: `stack.<branch>.parent`, `stack.<branch>.base`.
pub const SECTION: &str = "stack";
pub const KEY_PARENT: &str = "parent";
pub const KEY_BASE: &str = "base";
/// The operation-log tags.
pub const ACTION_CREATE: &str = "stack-create";
pub const ACTION_RESTACK: &str = "stack-restack";
pub const ACTION_PUSH: &str = "stack-push";

/// The pull request of a stacked branch, as the host lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackPullRequest {
    pub number: u64,
    pub url: String,
    /// `open`, `closed`, `merged`.
    pub state: String,
    /// The branch it merges into (should be the parent).
    pub base: String,
}

/// One branch of a stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackBranch {
    pub name: String,
    /// `None`: the bottom of the stack sits on the trunk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// The parent's tip the branch was last restacked onto.
    pub base: String,
    pub tip: String,
    /// Own commits (after `base`).
    pub commits: u32,
    /// The parent moved past `base`: restacking would move this branch.
    pub needs_restack: bool,
    /// Has an upstream on a remote.
    pub published: bool,
    /// Commits the remote has that this branch has not (after a restack: needs a force push).
    pub behind_remote: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<StackPullRequest>,
}

/// A stack from the trunk up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stack {
    /// The branch the stack sits on (`main`).
    pub trunk: String,
    /// Bottom first; a branch with two children starts a second stack above it.
    pub branches: Vec<StackBranch>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StackList {
    pub stacks: Vec<Stack>,
    /// Metadata that no longer fits (a parent that is gone), plain words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
}

/// What the app, the CLI and the MCP server call (strand C).
pub trait StackService: Send + Sync {
    fn list(&self, worktree: &Path) -> Result<StackList, AppError>;
    /// Records `branch` as stacked on `parent` (`base` = the merge base now).
    fn track(&self, worktree: &Path, branch: &str, parent: &str) -> Result<StackList, AppError>;
    fn untrack(&self, worktree: &Path, branch: &str) -> Result<StackList, AppError>;
    /// A new branch on top of `parent`, checked out and tracked.
    fn create(
        &self,
        worktree: &Path,
        name: &str,
        parent: &str,
    ) -> Result<OperationResult, AppError>;
    /// The dry run of restacking everything above `from` (inclusive).
    fn restack_plan(&self, worktree: &Path, from: &str) -> Result<DryRun, AppError>;
    fn restack(&self, worktree: &Path, from: &str) -> Result<OperationResult, AppError>;
    /// Force-with-lease push of the stack that holds `branch`, bottom up.
    fn push(&self, worktree: &Path, branch: &str) -> Result<OperationResult, AppError>;
    /// Opens the missing pull requests of the stack that holds `branch` (target: the parent).
    fn pull_requests(
        &self,
        worktree: &Path,
        branch: &str,
    ) -> Result<Vec<StackPullRequest>, AppError>;
}

/// The git-config key of `branch`'s `field` in `.git/gittailor/config`
/// (`stack.feature/ui.parent`).
pub fn config_key(branch: &str, field: &str) -> String {
    format!("{SECTION}.{branch}.{field}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn keys_are_git_config_subsections() {
        assert_eq!(
            super::config_key("feature/ui", super::KEY_PARENT),
            "stack.feature/ui.parent"
        );
    }
}

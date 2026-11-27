// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Rebase (wave 3, strand A; interface): interactive rebase as picks in memory, continue, skip,
//! abort, pull with rebase. The engine is the kit's `GitAction::Rebase` (tailor-kit `w3/rebase`,
//! `tk_git_types::rebase`); GitTailor owns the editor's model ([`RebaseTodo`]), the request the
//! app, the CLI and the MCP server send ([`RebaseRequest`]) and the commands around it.
//!
//! Rules (docs/wellen/welle-3.md, decisions 1 and 2):
//! - Every command that writes is one operation (`crate::undo::record`, snapshot before); the
//!   branch moves once, at the end, with a backup ref; undo puts everything back.
//! - [`RebaseService::preview`] is the dry run (`crate::dryrun::DryRun`, accepted with
//!   `dryrun_accept`): nothing in `.git` changes.
//! - A step that stops leaves Git's own `.git/rebase-merge/` behind, so `git status` and
//!   `git rebase --continue/--abort` agree with the app, and a rebase `git rebase` started is
//!   continued here the same way.
//! - Replacing published commits needs `allow_published`; on a protected branch (strand B) it is
//!   refused.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tk_git_types::GitPullResult;

use crate::AppError;
use crate::dryrun::DryRun;
use crate::oplog::OperationResult;

/// What a step does with its commit (the words of `git rebase -i`; the kit's
/// `GitRebaseStepKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RebaseStepKind {
    Pick,
    Reword,
    Edit,
    Squash,
    Fixup,
    Drop,
}

/// One line of the todo, applied in order (oldest first); the kit's `GitRebaseStep`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebaseStep {
    pub kind: RebaseStepKind,
    /// Full commit id.
    pub commit: String,
    /// `reword`, `squash`: the new message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// A rebase as the app asks for it: `git rebase [-i] [--autosquash] [--onto <onto>] <upstream>
/// <branch>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebaseRequest {
    /// The branch that moves; `None`: the current one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// What the commits are replayed on (branch, tag, commit).
    pub onto: String,
    /// Replay the commits after this one; `None`: after the merge base of `branch` and `onto`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    /// The todo; empty: pick every commit (with `autosquash` reordered as Git does).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<RebaseStep>,
    #[serde(default)]
    pub autosquash: bool,
    /// The user confirmed replacing commits that are on a remote (a force push follows).
    #[serde(default)]
    pub allow_published: bool,
}

/// One line of the editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebaseTodoItem {
    pub step: RebaseStep,
    pub subject: String,
    pub author: String,
    /// Unix seconds (author time).
    pub time: i64,
    /// The commit this `fixup!`/`squash!`/`amend!` commit folds into with autosquash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixup_of: Option<String>,
    /// The commit is on a remote-tracking branch (replacing it rewrites shared history).
    #[serde(default)]
    pub published: bool,
}

/// What the editor starts from (`RebaseService::todo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebaseTodo {
    /// The branch that moves (short name).
    pub branch: String,
    /// The commit the steps are replayed on.
    pub onto: String,
    /// The last commit not replayed.
    pub base: String,
    /// Oldest first.
    pub items: Vec<RebaseTodoItem>,
    /// Why the branch cannot be rewritten (protected), plain words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protected: Option<String>,
}

/// Why a rebase in progress stopped (the kit's `GitRebaseStop`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RebaseStop {
    Conflict,
    Edit,
    /// A reword or squash waits for its message.
    Message,
    /// Stopped by someone else (`git rebase` on the command line, `break`, `exec`).
    Other,
}

/// A rebase in progress (`.git/rebase-merge/`, also one `git rebase` started).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebaseProgress {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub onto: String,
    /// The branch's tip before the rebase (abort goes back there).
    pub orig_head: String,
    pub done: Vec<RebaseStep>,
    pub todo: Vec<RebaseStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped_at: Option<String>,
    pub stop: RebaseStop,
    /// Repository-relative, leading `/`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<String>,
    /// The message the stopped step proposes (reword, squash).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// The answer of start, continue, skip and pull: the operation, and where it stopped if it did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebaseOutcome {
    pub result: OperationResult,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped: Option<RebaseProgress>,
}

/// How `git_pull` integrates the upstream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PullMode {
    Merge,
    Rebase,
}

/// The operation-log tags of the rebase commands (the kit's action tags where there is one).
pub const ACTION_REBASE: &str = "rebase";
pub const ACTION_CONTINUE: &str = "rebase-continue";
pub const ACTION_SKIP: &str = "rebase-skip";
pub const ACTION_ABORT: &str = "abort";
pub const ACTION_PULL: &str = "pull-rebase";
/// Git's own folder of a stopped interactive rebase.
pub const REBASE_MERGE_DIR: &str = "rebase-merge";

/// What the app, the CLI and the MCP server call (strand A). All act on `worktree`.
pub trait RebaseService: Send + Sync {
    /// The editor's starting point (reads only).
    fn todo(&self, worktree: &Path, request: &RebaseRequest) -> Result<RebaseTodo, AppError>;
    /// The dry run: result graph, files, conflicts; kept for `dryrun_accept`.
    fn preview(&self, worktree: &Path, request: &RebaseRequest) -> Result<DryRun, AppError>;
    fn start(&self, worktree: &Path, request: &RebaseRequest) -> Result<RebaseOutcome, AppError>;
    fn progress(&self, worktree: &Path) -> Result<Option<RebaseProgress>, AppError>;
    fn continue_rebase(
        &self,
        worktree: &Path,
        message: Option<&str>,
    ) -> Result<RebaseOutcome, AppError>;
    fn skip(&self, worktree: &Path) -> Result<RebaseOutcome, AppError>;
    /// Back to where the rebase started (also one `git rebase` started).
    fn abort(&self, worktree: &Path) -> Result<OperationResult, AppError>;
    /// Fetch, then rebase the current branch onto its upstream.
    fn pull(&self, worktree: &Path) -> Result<RebaseOutcome, AppError>;
}

/// Seam in `Writer::pull`: how this repository pulls (`branch.<name>.rebase`, then
/// `pull.rebase`, `true`/`interactive`/`merges` count as rebase). Body: always merge, until
/// strand A lands.
pub fn pull_mode(worktree: &Path) -> Result<PullMode, AppError> {
    let _ = worktree;
    Ok(PullMode::Merge)
}

/// Seam in `Writer::pull` for [`PullMode::Rebase`] (strand A).
pub fn pull(writer: &crate::sync::Writer<'_>, worktree: &Path) -> Result<GitPullResult, AppError> {
    let _ = (writer, worktree);
    Err(AppError::coming(3, "A", "pull with rebase"))
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Git hooks and external tools (wave 3, strand F; interface).
//!
//! Hooks run as processes where `git` runs them, in the same order, with the same arguments,
//! stdin and environment (compared with marker hooks in the tests); `core.hooksPath` is honoured.
//! A failing `pre-commit`, `commit-msg`, `pre-push` or `pre-rebase` stops the action before
//! anything changes; `commit-msg` may change the message. Output is visible while it runs
//! (Tauri event [`OUTPUT_EVENT`]) and afterwards ([`HookService::runs`]). On Windows a hook
//! script needs `sh`: Git for Windows' `sh.exe`, else `PATH`; without it the app says which hooks
//! cannot run.
//!
//! External tools are the user's `diff.tool`/`merge.tool` (with `difftool.<t>.cmd`,
//! `mergetool.<t>.cmd`) or a known one; what a merge tool writes is taken as the resolution, as
//! one operation with a snapshot before it.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tk_git_types::actions::{GitAction, GitActionResult};

use crate::AppError;
use crate::oplog::OperationResult;

/// The Tauri event that carries hook output lines ([`HookOutput`]).
pub const OUTPUT_EVENT: &str = "hooks://output";
/// Output kept per run (bytes); the rest is cut with a note.
pub const MAX_OUTPUT: usize = 256 * 1024;
/// Runs kept in memory per repository.
pub const KEEP_RUNS: usize = 20;

/// The hooks GitTailor runs (the names of `githooks(5)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HookName {
    PreCommit,
    PrepareCommitMsg,
    CommitMsg,
    PostCommit,
    PreMergeCommit,
    PostMerge,
    PostCheckout,
    PrePush,
    PreRebase,
    PostRewrite,
}

impl HookName {
    pub const ALL: [HookName; 10] = [
        HookName::PreCommit,
        HookName::PrepareCommitMsg,
        HookName::CommitMsg,
        HookName::PostCommit,
        HookName::PreMergeCommit,
        HookName::PostMerge,
        HookName::PostCheckout,
        HookName::PrePush,
        HookName::PreRebase,
        HookName::PostRewrite,
    ];

    /// The file name in the hooks folder.
    pub fn file(self) -> &'static str {
        match self {
            HookName::PreCommit => "pre-commit",
            HookName::PrepareCommitMsg => "prepare-commit-msg",
            HookName::CommitMsg => "commit-msg",
            HookName::PostCommit => "post-commit",
            HookName::PreMergeCommit => "pre-merge-commit",
            HookName::PostMerge => "post-merge",
            HookName::PostCheckout => "post-checkout",
            HookName::PrePush => "pre-push",
            HookName::PreRebase => "pre-rebase",
            HookName::PostRewrite => "post-rewrite",
        }
    }

    /// Whether `--no-verify` skips it ([`HookService::skip_next`]).
    pub fn skippable(self) -> bool {
        matches!(
            self,
            HookName::PreCommit
                | HookName::CommitMsg
                | HookName::PrePush
                | HookName::PreMergeCommit
        )
    }
}

/// Where hooks come from and whether they can run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookEnvironment {
    /// The hooks folder (`core.hooksPath` or `.git/hooks`), absolute.
    pub hooks_path: String,
    /// The `sh` that runs hook scripts (Windows); `None` on Unix (the `#!` line decides).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<String>,
    /// Why some hooks cannot run, plain words (no `sh` on Windows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookInfo {
    pub name: HookName,
    pub path: String,
    /// Executable (Unix) or a script `sh` can run (Windows).
    pub runnable: bool,
}

/// One run of a hook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookRun {
    pub id: String,
    pub name: HookName,
    /// Unix milliseconds.
    pub started: i64,
    pub duration_ms: u64,
    /// `None`: still running, or killed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// stdout and stderr in the order they came, at most [`MAX_OUTPUT`].
    pub output: String,
    /// The action it belongs to (the kit's tag).
    pub action: String,
    #[serde(default)]
    pub cancelled: bool,
}

/// One line of output while a hook runs ([`OUTPUT_EVENT`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookOutput {
    pub run: String,
    pub line: String,
    #[serde(default)]
    pub stderr: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToolKind {
    Diff,
    Merge,
}

/// An external diff or merge tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalTool {
    pub kind: ToolKind,
    /// `difftool.<name>` / `mergetool.<name>`, or a known one (`opendiff`, `ksdiff`, `bc`,
    /// `vscode`, `meld`, …).
    pub name: String,
    /// The command line with `$LOCAL`, `$REMOTE`, `$BASE`, `$MERGED`.
    pub command: String,
    /// It is the configured `diff.tool` / `merge.tool`.
    #[serde(default)]
    pub configured: bool,
}

/// What `tools_open` opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OpenTarget {
    Terminal,
    /// Finder or Explorer.
    Folder,
    Editor,
}

/// What the app, the CLI and the MCP server call (strand F).
pub trait HookService: Send + Sync {
    fn environment(&self, worktree: &Path) -> Result<HookEnvironment, AppError>;
    fn list(&self, worktree: &Path) -> Result<Vec<HookInfo>, AppError>;
    /// The last runs, newest first.
    fn runs(&self, worktree: &Path) -> Result<Vec<HookRun>, AppError>;
    /// Kills the running hook `run` (the action it belongs to stops as if it failed).
    fn cancel(&self, worktree: &Path, run: &str) -> Result<(), AppError>;
    /// The next write in this repository skips the skippable hooks (`--no-verify`); in memory.
    fn skip_next(&self, worktree: &Path, skip: bool) -> Result<bool, AppError>;
    fn tools(&self, worktree: &Path) -> Result<Vec<ExternalTool>, AppError>;
    /// Opens `path` (repository-relative, leading `/`) from `from` (rev, `None`: `HEAD`) to the
    /// working file in the diff tool `tool` (`None`: the configured one).
    fn diff(
        &self,
        worktree: &Path,
        path: &str,
        from: Option<&str>,
        tool: Option<&str>,
    ) -> Result<(), AppError>;
    /// Resolves the conflicted `path` with the merge tool; what it saved is the resolution.
    fn merge(
        &self,
        worktree: &Path,
        path: &str,
        tool: Option<&str>,
    ) -> Result<OperationResult, AppError>;
    fn open(&self, worktree: &Path, target: OpenTarget, path: Option<&str>)
    -> Result<(), AppError>;
}

/// Seam before every kit step of `crate::sync::Writer`: runs the hooks `git` runs before
/// `action` (`pre-commit`, `prepare-commit-msg`, `commit-msg`, `pre-merge-commit`, `pre-push`,
/// `pre-rebase`). `Some`: the action to run instead (a message `commit-msg` changed). A failing
/// hook is an error and nothing changes. Body: no hooks, until strand F lands.
pub fn before_action(worktree: &Path, action: &GitAction) -> Result<Option<GitAction>, AppError> {
    let _ = (worktree, action);
    Ok(None)
}

/// Seam after every kit step of `crate::sync::Writer` that went through: the `post-*` hooks
/// (`post-commit`, `post-merge`, `post-checkout`, `post-rewrite`); their exit codes change
/// nothing. Body: nothing, until strand F lands.
pub fn after_action(worktree: &Path, action: &GitAction, done: &GitActionResult) {
    let _ = (worktree, action, done);
}

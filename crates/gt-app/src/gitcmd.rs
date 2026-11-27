// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! "Paste a Git command" (wave 4, strand A; interface): a command line from documentation or a
//! forum becomes a GitTailor step with explanation, plan or dry run, and undo. And the other way
//! round: every action shows its Git command ([`command_for`], [`annotate`]).
//!
//! The rules (docs/wellen/welle-4.md, decision 5):
//! - The text is split like a POSIX shell (single and double quotes, backslash, `#` comments).
//!   Only `git <subcommand> …` is recognised; pipes, redirections, `$(…)`, backticks, `git -C`,
//!   `-c key=value` and aliases are refused with a reason. Nothing is ever run in a shell and no
//!   `git` process is started.
//! - The forms in [`SUPPORTED`] become a [`CommandStep`]; everything else is explained and
//!   refused ("run this in a terminal"). Several commands (lines, `&&`, `;`) are shown and run
//!   one by one, each its own operation.
//! - A step that changes refs, index or files runs through `crate::sync::Writer` (or
//!   `crate::staging`) as one operation; its log entry carries the action's own tag. Rewriting
//!   forms are planned as a dry run first.
//! - Where GitTailor's result differs from `git`'s, [`ParsedCommand::exact`] is `false` and
//!   [`ParsedCommand::difference`] says how.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tk_git_types::actions::{GitAction, GitPlan};

use crate::AppError;
use crate::dryrun::DryRun;
use crate::oplog::OperationResult;
use crate::workspace::CloneRequest;

/// The longest text the parser accepts (bytes).
pub const MAX_INPUT: usize = 8 * 1024;

/// The subcommands strand A translates (their options: the table in `gitcmd/`). Everything
/// else is [`CommandKind::Unsupported`].
pub const SUPPORTED: &[&str] = &[
    "switch",
    "checkout",
    "branch",
    "merge",
    "pull",
    "push",
    "fetch",
    "remote",
    "stash",
    "revert",
    "cherry-pick",
    "reset",
    "restore",
    "tag",
    "commit",
    "rebase",
    "add",
    "rm",
    "clone",
    "log",
    "status",
    "diff",
    "show",
    "blame",
];

/// What a parsed command is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CommandKind {
    /// Opens a view; changes nothing.
    Read,
    /// Changes the repository: one operation with undo.
    Write,
    /// A Git command GitTailor does not run (`reason` says why).
    Unsupported,
    /// Not a Git command at all (`npm install`, `cd`, a pipe).
    NotGit,
}

/// Where a reading command leads in the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "view", rename_all = "kebab-case")]
pub enum CommandView {
    /// `git log`: the graph, at `rev` if given.
    Graph {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rev: Option<String>,
    },
    /// `git status`, `git diff` without revisions: the changes view.
    Changes,
    /// `git show <rev>`.
    Commit { rev: String },
    /// `git diff <from> [<to>] [-- <path>]`.
    Diff {
        from: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
    /// `git blame [<rev>] <path>`.
    Blame {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rev: Option<String>,
    },
    /// `git rebase -i <onto>`: the interactive editor of wave 3, strand A.
    RebaseEditor { onto: String },
}

/// What GitTailor does for one command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "kebab-case")]
pub enum CommandStep {
    /// A kit action (planned, then applied through `Writer`).
    Action { action: GitAction },
    /// `git add <paths>` (repository-relative, leading `/`).
    Stage { paths: Vec<String> },
    /// `git restore --staged <paths>`, `git reset <paths>`, `git rm --cached <paths>`.
    Unstage { paths: Vec<String> },
    /// `git clone`: the clone dialog, filled in.
    Clone { request: CloneRequest },
    /// A reading command.
    View { view: CommandView },
}

/// One option of a command, explained.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlagNote {
    /// As written (`-b`, `--force-with-lease`).
    pub flag: String,
    /// Plain words.
    pub meaning: String,
}

/// One command of the pasted text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedCommand {
    /// The words after shell splitting, starting with `git` (for `not-git`: as split).
    pub argv: Vec<String>,
    pub kind: CommandKind,
    /// What GitTailor does; `None` for `unsupported` and `not-git`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<CommandStep>,
    /// One sentence, plain words: what the command does.
    pub summary: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<FlagNote>,
    /// GitTailor's result equals `git`'s (refs, index, working files).
    pub exact: bool,
    /// How it differs when not `exact`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub difference: Option<String>,
    /// Why it is not run (`unsupported`, `not-git`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// The whole pasted text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandParse {
    pub input: String,
    pub commands: Vec<ParsedCommand>,
}

/// What a step would do: the kit's plan (with `command`), a dry run for rewriting steps, or
/// nothing for a view.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CommandPlan {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<GitPlan>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dry_run: Option<DryRun>,
}

/// What the app, the CLI and the MCP server call (strand A).
pub trait GitCommandService: Send + Sync {
    /// Splits and translates `text`; never runs anything. `worktree` resolves relative paths
    /// and revisions when given.
    fn parse(&self, worktree: Option<&Path>, text: &str) -> Result<CommandParse, AppError>;
    fn plan(&self, worktree: &Path, step: &CommandStep) -> Result<CommandPlan, AppError>;
    /// Runs a `write` step as one operation (a view or clone step is refused: the UI opens it).
    fn run(&self, worktree: &Path, step: &CommandStep) -> Result<OperationResult, AppError>;
}

/// Strand A's service (interface stub).
#[derive(Debug, Clone, Copy, Default)]
pub struct GitCommands;

fn coming() -> AppError {
    AppError::coming(4, "A", "Pasting a Git command")
}

impl GitCommandService for GitCommands {
    fn parse(&self, worktree: Option<&Path>, text: &str) -> Result<CommandParse, AppError> {
        let _ = (worktree, text);
        Err(coming())
    }

    fn plan(&self, worktree: &Path, step: &CommandStep) -> Result<CommandPlan, AppError> {
        let _ = (worktree, step);
        Err(coming())
    }

    fn run(&self, worktree: &Path, step: &CommandStep) -> Result<OperationResult, AppError> {
        let _ = (worktree, step);
        Err(coming())
    }
}

/// The Git command line(s) that do what `action` does ("every action shows its command").
/// Body: none, until strand A lands.
pub fn command_for(action: &GitAction) -> Vec<String> {
    let _ = action;
    Vec::new()
}

/// Seam in `crate::sync::Writer::plan`: sets `GitPlan.command` (kit `w4/interfaces`) from
/// [`command_for`]. Body: nothing, until strand A lands.
pub fn annotate(action: &GitAction, plan: &mut GitPlan) {
    let _ = (action, plan);
}

#[cfg(test)]
mod tests {
    #[test]
    fn supported_forms_are_unique_git_subcommands() {
        let mut seen = std::collections::HashSet::new();
        for s in super::SUPPORTED {
            assert!(seen.insert(*s), "{s} twice");
            assert!(s.chars().all(|c| c.is_ascii_lowercase() || c == '-'), "{s}");
        }
        assert!(!super::SUPPORTED.contains(&"bisect"), "left out in wave 4");
    }
}

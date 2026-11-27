// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! The operation log (wave 2, interface; strand A builds [`OperationLog`], strands B, C, E and F
//! record through it). It generalises the kit's action journal: one *operation* is one or more
//! kit actions plus GitTailor's own ref writes, with a snapshot before it, and every operation
//! can be undone (docs/wellen/welle-2.md, "Die Undo-Invarianten").
//!
//! Where everything lives (product principle 1: only `refs/gittailor/…` and `.git/gittailor/`,
//! all readable with `git`):
//!
//! - [`OPLOG_REF`]: a first-parent chain of commits, newest at the tip, one per finished
//!   operation. Tree: [`OPERATION_FILE`] (the [`Operation`]) and [`REFS_FILE`] (the ref state
//!   after it, `<oid> <name>` lines sorted by name; `HEAD` as `ref: <name>` or an id; without
//!   `refs/gittailor/*` and `refs/requesttailor/*`). Second parent: the snapshot before it.
//! - [`snapshot_ref`]: one ref per snapshot of a working tree (see `crate::timemachine`).
//! - [`parked_ref`]: changes parked for a branch (strand E), shaped like a `git stash` commit.
//! - [`PENDING_FILE`] in `.git/gittailor/`: the write-ahead record of the running operation
//!   ([`PendingOperation`]), written atomically after the snapshot and before the first change,
//!   removed after the log commit. Found at open: the operation was interrupted ([`Recovery`]).
//! - [`SETTINGS_FILE`] in `.git/gittailor/`: per-repository settings in Git's config format
//!   (`git config -f .git/gittailor/config --list`); `.git/config` is never written for them.
//! - The kit's journal `.git/gittailor/actions.jsonl` stays the undo record of a single kit
//!   action; an [`Operation`] lists the journal ids of its steps in [`Operation::kit_undo`].

use std::path::Path;

use serde::{Deserialize, Serialize};
use tk_git_types::GitPullResult;
use tk_git_types::actions::{GitRefMove, GitUndoEntry};

use crate::AppError;

/// The operation log: a commit chain (first parent = the previous operation).
pub const OPLOG_REF: &str = "refs/gittailor/oplog";
/// Prefix of the snapshot refs: `refs/gittailor/snapshots/<worktree>/<unix>-<n>`.
pub const SNAPSHOT_PREFIX: &str = "refs/gittailor/snapshots/";
/// Prefix of the parked changes: `refs/gittailor/parked/<worktree>/<branch, escaped>`.
pub const PARKED_PREFIX: &str = "refs/gittailor/parked/";
/// In the tree of an oplog commit: the [`Operation`] as JSON.
pub const OPERATION_FILE: &str = "operation.json";
/// In the tree of an oplog or snapshot commit: the ref state.
pub const REFS_FILE: &str = "refs";
/// In `.git/gittailor/`: the running operation.
pub const PENDING_FILE: &str = "pending.json";
/// In `.git/gittailor/`: per-repository settings (Git config format).
pub const SETTINGS_FILE: &str = "config";
/// The ref segment of the main working tree.
pub const MAIN_WORKTREE: &str = "main";

/// The ref segment of a working tree: [`MAIN_WORKTREE`] for the main one, `wt-<name>` for a
/// linked one (`<name>` as in `.git/worktrees/<name>`). Refs are shared by all working trees;
/// snapshots and parked changes are not.
pub fn worktree_segment(linked: Option<&str>) -> String {
    match linked {
        None => MAIN_WORKTREE.to_owned(),
        Some(name) => format!("wt-{}", escape(name)),
    }
}

/// `refs/gittailor/snapshots/<worktree>/<unix>-<n>`; `n` counts from 1 within one second.
pub fn snapshot_ref(worktree: &str, unix: i64, n: u32) -> String {
    format!("{SNAPSHOT_PREFIX}{worktree}/{unix}-{n}")
}

/// `refs/gittailor/parked/<worktree>/<branch>` with `%` as `%25` and `/` as `%2F`, so the
/// branches `a` and `a/b` do not collide (Git cannot keep a ref and a folder of the same name).
pub fn parked_ref(worktree: &str, branch: &str) -> String {
    format!("{PARKED_PREFIX}{worktree}/{}", escape(branch))
}

/// The branch name of a [`parked_ref`] (the part after `<worktree>/`).
pub fn parked_branch(escaped: &str) -> String {
    let mut out = String::with_capacity(escaped.len());
    let mut rest = escaped;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if let Some(after) = tail.strip_prefix("%2F") {
            out.push('/');
            rest = after;
        } else if let Some(after) = tail.strip_prefix("%25") {
            out.push('%');
            rest = after;
        } else {
            out.push('%');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

fn escape(name: &str) -> String {
    name.replace('%', "%25").replace('/', "%2F")
}

/// Who started an operation (product principle 6: the same log for all three).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OperationSource {
    App,
    Cli,
    Mcp,
}

/// One finished operation, as stored in [`OPERATION_FILE`].
///
/// `action` is the kit's `GitAction` tag (`commit`, `switch`, …) or one of GitTailor's own:
/// `stage`, `unstage`, `stage-patch`, `unstage-patch`, `discard-patch`, `restore-discard`,
/// `restore` (time machine), `undo`, `redo`, `accept-dry-run`, `switch-parked`, `unpark`,
/// `drop-parked`, `rescue-secret`. New tags are additive; the UI shows unknown ones by `summary`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Operation {
    /// `<unix>-<seq>`, sortable, unique in the repository; stays the same when retention
    /// re-links the chain.
    pub id: String,
    pub action: String,
    /// What was done, plain words; never a secret.
    pub summary: String,
    /// Unix seconds when it finished.
    pub time: i64,
    pub source: OperationSource,
    /// [`worktree_segment`] of the working tree it ran in.
    pub worktree: String,
    /// The refs it moved (real ids).
    pub refs: Vec<GitRefMove>,
    /// Working files it changed (repository-relative, leading `/`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// Full name of the snapshot taken before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
    /// Journal ids of its kit steps, in the order they ran.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kit_undo: Vec<String>,
    /// For `undo` and `redo`: the operation it took back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undoes: Option<String>,
    pub undoable: bool,
    /// It was interrupted and finished from a [`Recovery`] ("keep").
    #[serde(default)]
    pub interrupted: bool,
    /// Computed when read, never stored: why an undo would be refused now (plain words).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stale: Option<String>,
}

/// What a caller says when it starts an operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationStart {
    pub action: String,
    pub summary: String,
    pub source: OperationSource,
    /// For `undo` and `redo`: the operation it takes back (copied into [`Operation::undoes`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undoes: Option<String>,
}

/// The running operation: the content of [`PENDING_FILE`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingOperation {
    pub id: String,
    pub start: OperationStart,
    /// Unix seconds when it began.
    pub time: i64,
    pub worktree: String,
    /// Full name of the snapshot taken before the first change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
    /// Journal ids of the kit steps done so far.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kit_undo: Vec<String>,
}

/// The answer of every wave-2 command that runs an operation (restore, undo, redo, accepting a
/// dry run, a parked switch, a secret rescue).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationResult {
    /// What happened, plain words.
    pub message: String,
    pub operation: Operation,
    /// The working tree changed: the UI reloads what it shows of the repository.
    #[serde(default)]
    pub reload: bool,
    /// How a merge-like step ended (conflicts lead to the conflict views).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<GitPullResult>,
}

/// An operation that did not finish (the process ended while [`PENDING_FILE`] existed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recovery {
    pub id: String,
    pub action: String,
    pub summary: String,
    /// Unix seconds when it began.
    pub time: i64,
    /// The snapshot "back" restores; `None`: it ended before anything changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
    /// Kit steps that had finished.
    pub steps_done: u32,
    /// The repository differs from the state before the operation.
    pub changed: bool,
}

/// How the user answers a [`Recovery`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RecoveryChoice {
    /// Back to the state before the operation (itself an operation, undoable).
    Back,
    /// Keep the state as it is and log the operation as `interrupted`.
    Keep,
}

/// The operation log of one repository (strand A: `GitOperationLog` on the kit's state API).
/// Every write of GitTailor that changes refs, index or working files runs as
/// `begin` → kit steps (`step` after each) → `finish`; see the undo invariants.
pub trait OperationLog: Send + Sync {
    /// Takes the snapshot before (reason `before-action`, also with the time machine off),
    /// writes [`PENDING_FILE`] and returns the record. Refuses while another operation is
    /// pending in this working tree.
    fn begin(&self, worktree: &Path, start: OperationStart) -> Result<PendingOperation, AppError>;
    /// Records a finished kit step (its journal entry; `None` for a step without one) and
    /// rewrites [`PENDING_FILE`].
    fn step(
        &self,
        pending: &mut PendingOperation,
        undo: Option<&GitUndoEntry>,
    ) -> Result<(), AppError>;
    /// Writes the log commit and removes [`PENDING_FILE`]. `summary` replaces the start's
    /// summary (it says how it ended, also `failed: …`).
    fn finish(&self, pending: PendingOperation, summary: &str) -> Result<Operation, AppError>;
    /// Operations newest first, starting after `before` (an id), at most `limit`; `stale` set.
    fn list(
        &self,
        worktree: &Path,
        before: Option<&str>,
        limit: u32,
    ) -> Result<Vec<Operation>, AppError>;
    fn get(&self, worktree: &Path, id: &str) -> Result<Option<Operation>, AppError>;
    /// The interrupted operation of this working tree, if any.
    fn recovery(&self, worktree: &Path) -> Result<Option<Recovery>, AppError>;
    fn resolve_recovery(
        &self,
        worktree: &Path,
        choice: RecoveryChoice,
    ) -> Result<Option<OperationResult>, AppError>;
}

/// The environment variable of [`crash_point`].
pub const CRASH_ENV: &str = "GT_CRASH_AT";

/// A named step of an operation where the crash test (gate point A-5) ends the process: in
/// debug builds only, when `GT_CRASH_AT` equals `step`, the process aborts on the spot (no
/// unwinding, no cleanup, like a kill). Release builds ignore it.
pub fn crash_point(step: &str) {
    if cfg!(debug_assertions) && std::env::var(CRASH_ENV).is_ok_and(|v| v == step) {
        std::process::abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_data_model() {
        assert_eq!(worktree_segment(None), "main");
        assert_eq!(worktree_segment(Some("review")), "wt-review");
        assert_eq!(
            snapshot_ref("main", 1_700_000_000, 2),
            "refs/gittailor/snapshots/main/1700000000-2"
        );
        assert_eq!(
            parked_ref("wt-review", "feature/x%y"),
            "refs/gittailor/parked/wt-review/feature%2Fx%25y"
        );
        assert_eq!(parked_branch("feature%2Fx%25y"), "feature/x%y");
        assert_eq!(parked_branch("a%252F"), "a%2F");
    }

    #[test]
    fn parked_refs_of_nested_branches_do_not_collide() {
        let a = parked_ref("main", "a");
        let ab = parked_ref("main", "a/b");
        assert!(!ab.starts_with(&format!("{a}/")));
        for name in [&a, &ab, &snapshot_ref("wt-x", 1, 1), OPLOG_REF] {
            assert!(
                tk_git_types::actions::check_ref_name(name.trim_start_matches("refs/")).is_ok(),
                "{name}"
            );
        }
    }
}

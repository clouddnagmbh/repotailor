// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The undo contract (product principle 3): the classes of wave 1 and, since wave 2, the operation
//! log (`crate::oplog`, class [`Undo::Log`]; strand B builds [`UndoService`] and records every
//! write of `crate::sync::Writer` and the index commands there). Every command of the desktop app that is not read-only is listed here with the way it is
//! taken back. `npm test -w apps/desktop` fails when a command is neither here nor in the
//! `READ_ONLY` list of `apps/desktop/src/backend.ts`.
//!
//! The rules (details in `docs/wellen/welle-1.md`):
//! 1. What changes refs or working files runs through `GitApi.plan`/`apply`: the kit writes a backup
//!    ref `refs/repotailor/backup/<unix>/…` and a journal entry; `GitApi.undo` takes it back.
//! 2. Index changes are undone by their inverse command.
//! 3. What destroys work (discarding lines, deleting a key or a profile) first writes a restorable
//!    copy (backup ref, trash folder, `.bak` file).
//! 4. Push is fast-forward only, never force. Its undo (decided 27.11.2026) sets the remote branch
//!    back with a lease against the pushed value, only while the remote still points there, and
//!    never on a protected branch unless the repository allows it; else it is refused and a
//!    revert commit is offered. What stays `Remote` is what lives on the Git host only.
//! 5. Since wave 2, every operation that changes refs, index or working files is recorded in the
//!    operation log with a snapshot before it; undo is itself an operation, its undo is the redo
//!    (the invariants: docs/wellen/welle-2.md).

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};
use tk_git_types::actions::{GitActionResult, GitUndoEntry};

use crate::AppError;
use crate::oplog::{
    Operation, OperationLog, OperationResult, OperationSource, OperationStart, PendingOperation,
};
use crate::sync::Writer;

/// How a write command is taken back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Undo {
    /// Kit journal and backup ref (`GitApi.undo`).
    Journal,
    /// The opposite command undoes it (stage/unstage, set/forget).
    Inverse,
    /// A restorable copy is kept first (backup ref of the working files, trash folder, `.bak`).
    Trash,
    /// Lives on the Git host and is taken back there (a pull request is closed on the host);
    /// loses nothing locally.
    Remote,
    /// Wave 2: recorded in the operation log with a snapshot before it; `UndoApi.undo` takes it
    /// back (and its undo is the redo).
    Log,
    /// Wave 2: writes only RepoTailor's own points in time (`refs/repotailor/snapshots/…`) and
    /// changes nothing of the repository's state; retention removes them.
    Own,
}

/// Every write command of wave 1 and its [`Undo`] class, by Tauri command name.
pub const WRITE_COMMANDS: &[(&str, Undo)] = &[
    // Wave 0: the list of open tabs (`repositories.json`), closing undoes opening.
    ("tabs_pick", Undo::Inverse),
    ("tabs_open", Undo::Inverse),
    ("tabs_activate", Undo::Inverse),
    ("tabs_close", Undo::Inverse),
    ("tabs_reorder", Undo::Inverse),
    // Strand A: SSH.
    ("ssh_generate_key", Undo::Inverse),
    ("ssh_import_key", Undo::Inverse),
    ("ssh_delete_key", Undo::Trash),
    ("ssh_restore_key", Undo::Inverse),
    ("ssh_set_passphrase", Undo::Inverse),
    ("ssh_forget_passphrase", Undo::Inverse),
    ("ssh_remove_known_host", Undo::Trash),
    ("ssh_answer_host_key", Undo::Inverse),
    // Strand B: staging.
    ("git_stage", Undo::Inverse),
    ("git_unstage", Undo::Inverse),
    ("git_stage_patch", Undo::Inverse),
    ("git_unstage_patch", Undo::Inverse),
    ("git_discard_patch", Undo::Trash),
    // Takes the lines of the last discard back; keeps a backup ref of the file as it is first.
    ("git_restore_discard", Undo::Journal),
    // Strand C: repositories.
    ("repos_set_sync_settings", Undo::Inverse),
    // Wave 7: the terminal page, its key of the same file.
    ("terminal_set_settings", Undo::Inverse),
    ("repos_clone", Undo::Inverse),
    ("repos_init", Undo::Inverse),
    // Strand D: signing.
    ("signing_allow_signer", Undo::Trash),
    ("signing_remove_signer", Undo::Trash),
    // Strand E: profiles.
    ("profiles_save", Undo::Trash),
    ("profiles_delete", Undo::Trash),
    ("profiles_set_default", Undo::Trash),
    ("profiles_assign", Undo::Inverse),
    // Strand F: commit and sync. `git_apply` runs every `GitAction` (commit, amend, pull, branch
    // actions, push and publish, ...) with a backup ref and a journal entry. The direct commands
    // below are thin forms of the same actions.
    ("git_apply", Undo::Journal),
    ("git_undo", Undo::Journal),
    ("git_commit", Undo::Journal),
    ("git_commit_staged", Undo::Journal),
    ("git_checkout", Undo::Journal),
    ("git_create_branch", Undo::Journal),
    ("git_pull", Undo::Journal),
    ("git_resolve", Undo::Journal),
    ("git_resolve_text", Undo::Journal),
    ("git_push", Undo::Journal),
    ("git_set_identity", Undo::Trash),
    ("git_set_credentials", Undo::Inverse),
    ("git_delete_credentials", Undo::Inverse),
    ("review_set_token", Undo::Inverse),
    ("review_delete_token", Undo::Inverse),
    ("review_create", Undo::Remote),
    // Wave 7 follow-up: a comment on a pull request lives on the Git host only.
    ("review_comment", Undo::Remote),
    // ---- Wave 2 (interface commit). Strand A: time machine.
    ("tm_snapshot", Undo::Own),
    ("tm_restore", Undo::Log),
    ("tm_set_settings", Undo::Inverse),
    ("tm_resolve_recovery", Undo::Log),
    // Strand B: undo and redo are operations themselves.
    ("undo_undo", Undo::Log),
    ("undo_redo", Undo::Log),
    // Strand C: a dry run and discarding it touch memory only (read-only); accepting writes.
    ("dryrun_accept", Undo::Log),
    // Strand E: switching without a stash.
    ("parking_switch", Undo::Log),
    ("parking_unpark", Undo::Log),
    ("parking_drop", Undo::Trash),
    ("parking_set_settings", Undo::Inverse),
    // Strand F: the secret rescue (rewrite with backup refs).
    ("secrets_rescue", Undo::Log),
    // ---- Wave 3 (interface commit). Every `Log` command is one operation (`record`, snapshot
    // before it); the rewriting ones have a dry run (`rebase_preview`, `stacks_restack_plan`).
    // Strand A: rebase.
    ("rebase_start", Undo::Log),
    ("rebase_continue", Undo::Log),
    ("rebase_skip", Undo::Log),
    ("rebase_abort", Undo::Log),
    ("rebase_pull", Undo::Log),
    // Strand B: force push with lease, protected branches.
    ("lease_set_protected", Undo::Inverse),
    ("lease_push", Undo::Log),
    // Strand C: stacked branches and git-flow.
    ("stacks_track", Undo::Inverse),
    ("stacks_untrack", Undo::Inverse),
    ("stacks_create", Undo::Log),
    ("stacks_restack", Undo::Log),
    ("stacks_push", Undo::Log),
    ("stacks_pull_requests", Undo::Remote),
    ("flow_init", Undo::Log),
    ("flow_start", Undo::Log),
    ("flow_finish", Undo::Log),
    // Strand D: submodules, sparse checkout, worktrees.
    ("submodules_update", Undo::Log),
    ("submodules_add", Undo::Log),
    ("submodules_remove", Undo::Log),
    ("submodules_commit", Undo::Log),
    ("sparse_set", Undo::Log),
    ("worktrees_add", Undo::Inverse),
    ("worktrees_remove", Undo::Trash),
    // Strand E: LFS.
    ("lfs_pull", Undo::Log),
    ("lfs_track", Undo::Log),
    ("lfs_untrack", Undo::Log),
    // Strand F: hooks and external tools.
    ("hooks_skip_next", Undo::Inverse),
    ("tools_merge", Undo::Log),
    // Strand G: plugins.
    ("plugins_set_enabled", Undo::Inverse),
    ("plugins_install", Undo::Inverse),
    ("plugins_remove", Undo::Trash),
    // Strand H: more hosts.
    ("hosts_save", Undo::Inverse),
    ("hosts_remove", Undo::Inverse),
    // Wave 4 (interface commit). Strand A: a pasted command runs as the operation of its action.
    ("gitcmd_run", Undo::Log),
    // Strand B: repository maintenance (local branches only, one operation).
    ("maintenance_cleanup", Undo::Log),
    // Strand C: the practice ground (a new repository like `repos_init`; removing keeps a copy).
    ("practice_start", Undo::Inverse),
    ("practice_reset", Undo::Log),
    ("practice_remove", Undo::Trash),
    // Strand D: team rules (`team_init` writes a new working file).
    ("team_trust_hooks", Undo::Inverse),
    ("team_init", Undo::Log),
    // Strand E: AI settings and keys of this device; AI calls change nothing (`READ_ONLY`).
    ("ai_set_settings", Undo::Inverse),
    ("ai_delete_key", Undo::Inverse),
    ("ai_set_profile_key", Undo::Inverse),
    ("ai_delete_profile_key", Undo::Inverse),
    ("ai_set_device_opt_out", Undo::Inverse),
    ("ai_confirm_preview", Undo::Inverse),
    // Wave 7 (interface commit). Strand B: repository groups live in `repositories.json` next to
    // the tabs; the opposite command undoes each (open ↔ close, create ↔ remove).
    ("tabs_groups_create", Undo::Inverse),
    ("tabs_groups_rename", Undo::Inverse),
    ("tabs_groups_assign", Undo::Inverse),
    ("tabs_groups_collapse", Undo::Inverse),
    ("tabs_groups_remove", Undo::Inverse),
    ("tabs_groups_open", Undo::Inverse),
    ("tabs_groups_close", Undo::Inverse),
    // Strand E: a lockfile written again is one operation with a snapshot before it.
    ("lockfile_regenerate", Undo::Log),
    // Wave 8: going back to the previous branch is a switch (kit journal entry, snapshot).
    ("git_switch_back", Undo::Journal),
];

/// What `UndoApi.state` answers for the active repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoState {
    /// The newest operation that can be taken back (with `stale` when it would be refused).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<Operation>,
    /// The newest undo that can be taken back in turn (redo).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redo: Option<Operation>,
}

/// What the app, the CLI and the MCP server call (strand B). ⌘/Ctrl+Z is `undo` of
/// `state().undo`, ⇧⌘Z/Ctrl+Shift+Z is `redo` of `state().redo`.
pub trait UndoService: Send + Sync {
    fn state(&self, worktree: &Path) -> Result<UndoState, AppError>;
    /// Takes the operation `id` back (refused with `stale` when the repository moved since).
    fn undo(&self, worktree: &Path, id: &str) -> Result<OperationResult, AppError>;
    /// Takes the undo `id` back.
    fn redo(&self, worktree: &Path, id: &str) -> Result<OperationResult, AppError>;
}

// ---- the log every write records through (strand B) -----------------------------------------

static LOG: RwLock<Option<Arc<dyn OperationLog>>> = RwLock::new(None);

/// Installs the operation log of this process (the app: strand A's `GitOperationLog`; tests: a
/// fake). Until one is installed nothing is logged and every write behaves as in wave 1.
pub fn install_operation_log(log: Arc<dyn OperationLog>) {
    *LOG.write().unwrap_or_else(|e| e.into_inner()) = Some(log);
}

/// The installed operation log, if any.
pub fn operation_log() -> Option<Arc<dyn OperationLog>> {
    LOG.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// One running operation (`begin` → kit steps → `finish`, the undo invariant 1). Without an
/// installed log it records nothing.
pub struct Recording {
    log: Option<Arc<dyn OperationLog>>,
    pending: Option<PendingOperation>,
}

impl Recording {
    /// Starts an operation: the log takes the snapshot before and writes `pending.json`.
    pub fn begin(
        worktree: &Path,
        action: &str,
        summary: &str,
        undoes: Option<&str>,
    ) -> Result<Self, AppError> {
        Self::begin_as(
            crate::oplog::current_actor().as_deref(),
            worktree,
            action,
            summary,
            undoes,
        )
    }

    /// [`Recording::begin`] for `actor`: who exactly starts it, when that is not the actor of
    /// the process ([`crate::oplog::set_actor`]).
    pub fn begin_as(
        actor: Option<&str>,
        worktree: &Path,
        action: &str,
        summary: &str,
        undoes: Option<&str>,
    ) -> Result<Self, AppError> {
        let log = operation_log();
        let pending = match &log {
            Some(log) => Some(log.begin(
                worktree,
                OperationStart {
                    action: action.to_owned(),
                    summary: summary.to_owned(),
                    source: OperationSource::current(),
                    actor: actor.and_then(crate::oplog::clean_actor),
                    undoes: undoes.map(str::to_owned),
                },
            )?),
            None => None,
        };
        Ok(Self { log, pending })
    }

    /// The snapshot the log took before the operation.
    pub fn snapshot(&self) -> Option<&str> {
        self.pending.as_ref()?.snapshot.as_deref()
    }

    /// A kit step finished (its journal entry, `None` for a step without one).
    pub fn step(&mut self, entry: Option<&GitUndoEntry>) -> Result<(), AppError> {
        match (&self.log, &mut self.pending) {
            (Some(log), Some(pending)) => log.step(pending, entry),
            _ => Ok(()),
        }
    }

    /// Writes the log entry; `summary` says how it ended.
    pub fn finish(self, summary: &str) -> Result<Option<Operation>, AppError> {
        match (self.log, self.pending) {
            (Some(log), Some(pending)) => log.finish(pending, summary).map(Some),
            _ => Ok(None),
        }
    }
}

/// Runs `run` as one operation `action`: a failure is logged too (`failed: …`, undoable like
/// any other), then returned. `done` says in plain words how it ended.
pub fn record<T>(
    worktree: &Path,
    action: &str,
    summary: &str,
    undoes: Option<&str>,
    run: impl FnOnce(&mut Recording) -> Result<T, AppError>,
    done: impl FnOnce(&T) -> String,
) -> Result<(T, Option<Operation>), AppError> {
    record_as(
        crate::oplog::current_actor().as_deref(),
        worktree,
        action,
        summary,
        undoes,
        run,
        done,
    )
}

/// [`record`] for `actor`: the operation carries it ([`Operation::actor`]) instead of the
/// actor of the process.
pub fn record_as<T>(
    actor: Option<&str>,
    worktree: &Path,
    action: &str,
    summary: &str,
    undoes: Option<&str>,
    run: impl FnOnce(&mut Recording) -> Result<T, AppError>,
    done: impl FnOnce(&T) -> String,
) -> Result<(T, Option<Operation>), AppError> {
    let mut rec = Recording::begin_as(actor, worktree, action, summary, undoes)?;
    // Wave 3, strand C: the stack metadata lives outside the snapshot and the kit's journal.
    // What an operation changes of it is kept; an undo (or redo) takes it back with the rest.
    let meta = crate::stacks::before_operation(worktree, rec.snapshot());
    let result = run(&mut rec).and_then(|value| {
        if let Some(id) = undoes {
            crate::stacks::take_back_meta(worktree, id)?;
        }
        Ok(value)
    });
    crate::stacks::after_operation(meta);
    match result {
        Ok(value) => {
            let op = rec.finish(&done(&value))?;
            Ok((value, op))
        }
        Err(e) => {
            // The error the user sees is the operation's, not the log's.
            let _ = rec.finish(&format!("failed: {e}"));
            Err(e)
        }
    }
}

// ---- stale, state, undo, redo -----------------------------------------------------------------

/// The journal entries of `op`'s kit steps, in the order they ran, with `stale` set; `None`
/// when it has none or one has left the journal (then the snapshot before is the way back).
fn kit_steps(repo: &tk_git::Repo, op: &Operation) -> Result<Option<Vec<GitUndoEntry>>, AppError> {
    if op.kit_undo.is_empty() {
        return Ok(None);
    }
    let mut out = Vec::new();
    for id in &op.kit_undo {
        match repo.action(id)? {
            Some(e) => out.push(e),
            None => return Ok(None),
        }
    }
    Ok(Some(out))
}

/// Short, readable name of a ref for the stale message.
fn ref_label(name: &str) -> String {
    if name == "HEAD" {
        return "the current commit".into();
    }
    name.strip_prefix("refs/heads/")
        .or_else(|| name.strip_prefix("refs/tags/"))
        .or_else(|| name.strip_prefix("refs/remotes/"))
        .unwrap_or(name)
        .to_owned()
}

/// Why an undo of `op` would be refused now, in plain words (undo invariant 3), `None` when it
/// can be taken back. Through the kit's journal when its steps are still there (refs, `HEAD`,
/// configuration, stash, staged changes and files it wrote); else the refs it moved, compared
/// with what they are now.
pub fn staleness(worktree: &Path, op: &Operation) -> Result<Option<String>, AppError> {
    // Wave 3, strand D: submodules, sparse checkout and worktrees keep their own undo record.
    if let Some(stale) = crate::submodules::staleness(worktree, op)? {
        return Ok(stale);
    }
    let repo = crate::git::open(worktree)?;
    if let Some(steps) = kit_steps(&repo, op)? {
        // The newest step decides: earlier ones may have moved what a later one moved again.
        if let Some(stale) = steps.last().and_then(|e| e.stale.clone()) {
            return Ok(Some(stale));
        }
        for step in &steps {
            if let Some(refusal) = crate::sync::protected_push_refusal(&repo, &step.id)? {
                return Ok(Some(refusal));
            }
        }
        return Ok(None);
    }
    if op.snapshot.is_none() {
        return Ok(Some(
            "There is no snapshot from before it, so it cannot be taken back.".into(),
        ));
    }
    let state = repo.ref_state()?;
    let peel = |v: Option<&tk_git::state::RefValue>| -> Option<String> {
        use tk_git::state::RefValue;
        match v? {
            RefValue::Id(id) => Some(id.clone()),
            RefValue::Symbolic(n) => match state.refs.get(n)? {
                RefValue::Id(id) => Some(id.clone()),
                RefValue::Symbolic(_) => None,
            },
        }
    };
    let mut moved: Vec<String> = Vec::new();
    for m in &op.refs {
        if m.name.starts_with("refs/repotailor/") || m.name.starts_with("refs/requesttailor/") {
            continue;
        }
        let now = if m.name == "HEAD" {
            peel(Some(&state.head))
        } else {
            peel(state.refs.get(&m.name))
        };
        if now != m.after {
            let label = ref_label(&m.name);
            if !moved.contains(&label) {
                moved.push(label);
            }
        }
    }
    Ok((!moved.is_empty()).then(|| {
        format!(
            "{} changed since, so undoing would lose newer work.",
            moved.join(", ")
        )
    }))
}

/// Which operations are in effect, newest first: an undo cancels what it took back, a redo
/// cancels the undo (and so brings what that undo took back into effect again).
fn in_effect(ops: &[Operation]) -> Vec<&Operation> {
    let mut cancelled: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    for op in ops {
        if cancelled.contains(op.id.as_str()) {
            continue;
        }
        if let Some(t) = &op.undoes {
            cancelled.insert(t.as_str());
        }
        out.push(op);
    }
    out
}

/// It changed something (a refused action logged as `failed` without effect has nothing to
/// take back).
fn has_effect(op: &Operation) -> bool {
    !op.refs.is_empty() || !op.files.is_empty() || !op.kit_undo.is_empty()
}

/// The operations of strand E (parking), taken back by `parking::GitParking::undo_operation`.
const PARKING_ACTIONS: [&str; 3] = ["switch-parked", "unpark", "drop-parked"];

/// How many operations [`state`] looks at.
const STATE_DEPTH: u32 = 200;

/// What ⌘/Ctrl+Z and ⇧⌘Z/Ctrl+Shift+Z would take back in `worktree` (with `stale` set where
/// they would be refused). `undo`: the newest operation in effect that is no undo; `redo`: the
/// newest undo in effect, as long as no new operation came after it (redos in between do not
/// count).
pub fn state(worktree: &Path) -> Result<UndoState, AppError> {
    let Some(log) = operation_log() else {
        return Ok(UndoState {
            undo: None,
            redo: None,
        });
    };
    let ops = log.list(worktree, None, STATE_DEPTH)?;
    let active = in_effect(&ops);
    let undo = active
        .iter()
        .find(|o| {
            o.action != "undo" && (has_effect(o) || crate::submodules::has_effect(worktree, o))
        })
        .map(|o| (*o).clone());
    let redo = active
        .iter()
        .find(|o| o.action != "redo")
        .filter(|o| o.action == "undo")
        .map(|o| (*o).clone());
    let with_stale = |op: Option<Operation>| -> Result<Option<Operation>, AppError> {
        match op {
            Some(mut op) => {
                op.stale = staleness(worktree, &op)?;
                Ok(Some(op))
            }
            None => Ok(None),
        }
    };
    Ok(UndoState {
        undo: with_stale(undo)?,
        redo: with_stale(redo)?,
    })
}

/// Sets the repository to the snapshot `target` inside the running operation (refs, `HEAD`,
/// index with its conflict stages, merge files, working files), expecting what `expected`
/// holds: the way back when the kit's journal no longer has an operation's steps.
fn restore_snapshot(worktree: &Path, target: &str, expected: Option<&str>) -> Result<(), AppError> {
    let expected = match expected {
        Some(e) => e.to_owned(),
        // No log installed (tests of wave 1 paths): what the repository holds now is expected.
        None => {
            let repo = crate::git::open(worktree)?;
            crate::timemachine::write_snapshot(
                &repo,
                worktree,
                crate::timemachine::SnapshotReason::BeforeAction,
                None,
                crate::timemachine::unix_now(),
            )?
            .reference
        }
    };
    crate::timemachine::restore_state(worktree, target, &expected).map(|_| ())
}

impl Writer<'_> {
    /// Takes the operation `id` back (⌘/Ctrl+Z): itself an operation (`undo`, with a snapshot
    /// before it and `undoes` = `id`), refused without any change when it is stale.
    pub fn undo_operation(&self, worktree: &Path, id: &str) -> Result<OperationResult, AppError> {
        self.take_back(worktree, id, false)
    }

    /// Takes the undo `id` back (⇧⌘Z/Ctrl+Shift+Z): the state after the original operation
    /// comes back identically.
    pub fn redo_operation(&self, worktree: &Path, id: &str) -> Result<OperationResult, AppError> {
        self.take_back(worktree, id, true)
    }

    fn take_back(
        &self,
        worktree: &Path,
        id: &str,
        redo: bool,
    ) -> Result<OperationResult, AppError> {
        let (verb, tag) = if redo {
            ("redo", "redo")
        } else {
            ("undo", "undo")
        };
        let log = operation_log()
            .ok_or_else(|| AppError::unsupported("There is no operation log to undo from."))?;
        let op = log
            .get(worktree, id)?
            .ok_or_else(|| AppError::not_found(format!("There is no operation {id}.")))?;
        if redo && op.action != "undo" {
            return Err(AppError::invalid("Only an undo can be redone."));
        }
        if let Some(stale) = staleness(worktree, &op)? {
            return Err(AppError::Git {
                message: format!("Cannot {verb}: {stale}"),
            });
        }
        let what = op
            .summary
            .strip_prefix("Undid: ")
            .or_else(|| op.summary.strip_prefix("Redid: "))
            .unwrap_or(&op.summary)
            .to_owned();
        let summary = if redo {
            format!("Redid: {what}")
        } else {
            format!("Undid: {what}")
        };
        let repo = self.open(worktree)?;
        let steps = kit_steps(&repo, &op)?;
        let (reload, operation) = record(
            worktree,
            tag,
            &summary,
            Some(id),
            |rec| match &steps {
                // Strand E's operations hold a parked ref and an index tree the kit's journal
                // cannot: parking takes them back itself (its kit steps included).
                _ if PARKING_ACTIONS.contains(&op.action.as_str()) => {
                    crate::parking::GitParking::new(self, log.as_ref())
                        .undo_operation(worktree, &op)?;
                    rec.step(None)?;
                    Ok(true)
                }
                // Wave 3, strand D: submodules, sparse checkout and worktrees live partly
                // outside the snapshot and the kit's journal; their own record takes them back.
                _ if crate::submodules::owns(worktree, &op)? => {
                    crate::submodules::take_back(worktree, &op)?;
                    rec.step(None)?;
                    Ok(true)
                }
                // The kit takes its steps back in reverse order (push with a lease, the
                // configuration, the stash list live there); each undo is journaled itself.
                Some(steps) => {
                    let mut reload = false;
                    for step in steps.iter().rev() {
                        let r = self.undo(worktree, &step.id)?;
                        reload |= r.reload;
                        rec.step(r.undo.as_ref())?;
                    }
                    Ok(reload)
                }
                None => {
                    let target = op.snapshot.as_deref().ok_or_else(|| AppError::Git {
                        message: format!("Cannot {verb}: there is no snapshot from before it."),
                    })?;
                    restore_snapshot(worktree, target, rec.snapshot())?;
                    rec.step(None)?;
                    Ok(true)
                }
            },
            |_| summary.clone(),
        )?;
        let operation = operation.ok_or_else(|| AppError::Git {
            message: format!("The {verb} was not logged."),
        })?;
        Ok(OperationResult {
            message: summary,
            operation,
            reload,
            outcome: None,
        })
    }
}

/// The operation in `worktree` that holds the kit journal entry `entry` as a step.
pub fn operation_of(worktree: &Path, entry: &str) -> Result<Option<Operation>, AppError> {
    let Some(log) = operation_log() else {
        return Ok(None);
    };
    Ok(log
        .list(worktree, None, STATE_DEPTH)?
        .into_iter()
        .find(|o| o.kit_undo.iter().any(|k| k == entry)))
}

/// A result of the kit's form for an undo that ran as an operation.
pub(crate) fn as_action_result(r: OperationResult) -> GitActionResult {
    GitActionResult {
        message: r.message,
        undo: None,
        outcome: r.outcome,
        reload: r.reload,
    }
}

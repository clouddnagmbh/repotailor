// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The operation log (wave 2, interface; strand A builds [`OperationLog`], strands B, C, E and F
//! record through it). It generalises the kit's action journal: one *operation* is one or more
//! kit actions plus RepoTailor's own ref writes, with a snapshot before it, and every operation
//! can be undone (docs/wellen/welle-2.md, "Die Undo-Invarianten").
//!
//! Where everything lives (product principle 1: only `refs/repotailor/…` and `.git/repotailor/`,
//! all readable with `git`):
//!
//! - [`OPLOG_REF`]: a first-parent chain of commits, newest at the tip, one per finished
//!   operation. Tree: [`OPERATION_FILE`] (the [`Operation`]) and [`REFS_FILE`] (the ref state
//!   after it, `<oid> <name>` lines sorted by name; `HEAD` as `ref: <name>` or an id; without
//!   `refs/repotailor/*` and `refs/requesttailor/*`). Second parent: the snapshot before it.
//! - [`snapshot_ref`]: one ref per snapshot of a working tree (see `crate::timemachine`).
//! - [`parked_ref`]: changes parked for a branch (strand E), shaped like a `git stash` commit.
//! - [`PENDING_FILE`] in `.git/repotailor/`: the write-ahead record of the running operation
//!   ([`PendingOperation`]), written atomically after the snapshot and before the first change,
//!   removed after the log commit. Found at open: the operation was interrupted ([`Recovery`]).
//! - [`SETTINGS_FILE`] in `.git/repotailor/`: per-repository settings in Git's config format
//!   (`git config -f .git/repotailor/config --list`); `.git/config` is never written for them.
//! - The kit's journal `.git/repotailor/actions.jsonl` stays the undo record of a single kit
//!   action; an [`Operation`] lists the journal ids of its steps in [`Operation::kit_undo`].

use std::path::Path;

use serde::{Deserialize, Serialize};
use tk_git_types::GitPullResult;
use tk_git_types::actions::{GitRefMove, GitUndoEntry};

use crate::AppError;

/// The operation log: a commit chain (first parent = the previous operation).
pub const OPLOG_REF: &str = "refs/repotailor/oplog";
/// Prefix of the snapshot refs: `refs/repotailor/snapshots/<worktree>/<unix>-<n>`.
pub const SNAPSHOT_PREFIX: &str = "refs/repotailor/snapshots/";
/// Prefix of the parked changes: `refs/repotailor/parked/<worktree>/<branch, escaped>`.
pub const PARKED_PREFIX: &str = "refs/repotailor/parked/";
/// In the tree of an oplog commit: the [`Operation`] as JSON.
pub const OPERATION_FILE: &str = "operation.json";
/// In the tree of an oplog or snapshot commit: the ref state.
pub const REFS_FILE: &str = "refs";
/// In `.git/repotailor/`: the running operation.
pub const PENDING_FILE: &str = "pending.json";
/// In `.git/repotailor/`: per-repository settings (Git config format).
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

/// `refs/repotailor/snapshots/<worktree>/<unix>-<n>`; `n` counts from 1 within one second.
pub fn snapshot_ref(worktree: &str, unix: i64, n: u32) -> String {
    format!("{SNAPSHOT_PREFIX}{worktree}/{unix}-{n}")
}

/// `refs/repotailor/parked/<worktree>/<branch>` with `%` as `%25` and `/` as `%2F`, so the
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

static SOURCE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Sets who starts the operations of this process (wave 4, strand F: `repotailor` sets
/// [`OperationSource::Cli`] once at start; the app keeps the default [`OperationSource::App`]).
pub fn set_source(source: OperationSource) {
    let n = match source {
        OperationSource::App => 0,
        OperationSource::Cli => 1,
        OperationSource::Mcp => 2,
    };
    SOURCE.store(n, std::sync::atomic::Ordering::Relaxed);
}

impl OperationSource {
    /// Who starts the operations of this process (see [`set_source`]).
    pub fn current() -> Self {
        match SOURCE.load(std::sync::atomic::Ordering::Relaxed) {
            1 => Self::Cli,
            2 => Self::Mcp,
            _ => Self::App,
        }
    }
}

/// Longest [`Operation::actor`], in characters.
pub const ACTOR_MAX: usize = 64;

static ACTOR: std::sync::RwLock<Option<String>> = std::sync::RwLock::new(None);

/// The actor as stored: free text (for instance `agent:claude-code#3`), control characters
/// dropped, at most [`ACTOR_MAX`] characters; blank is no actor.
pub fn clean_actor(actor: &str) -> Option<String> {
    let text: String = actor
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(ACTOR_MAX)
        .collect();
    let text = text.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// Sets who exactly starts the operations of this process, next to [`set_source`] (the MCP
/// server sets the client it talks to); `None` clears it. The app and the CLI have none.
pub fn set_actor(actor: Option<&str>) {
    *ACTOR.write().unwrap_or_else(|e| e.into_inner()) = actor.and_then(clean_actor);
}

/// The actor of this process (see [`set_actor`]).
pub fn current_actor() -> Option<String> {
    ACTOR.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// One finished operation, as stored in [`OPERATION_FILE`].
///
/// `action` is the kit's `GitAction` tag (`commit`, `switch`, …) or one of RepoTailor's own:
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
    /// Who exactly started it, when the source says more than app, CLI or MCP (free text, at
    /// most [`ACTOR_MAX`] characters, never a secret). Older logs have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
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
    /// Copied into [`Operation::actor`] (cleaned by [`clean_actor`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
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
/// Every write of RepoTailor that changes refs, index or working files runs as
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

// ---- the operation log (strand A) -------------------------------------------------------------

/// The operation log on the kit's state API (`tk_git::state`): the log commit of a finished
/// operation holds [`OPERATION_FILE`], [`REFS_FILE`] and the state *after* it in the snapshot
/// layout (`files/`, `index/`, `conflicts/`, `merge/`, `skipped`), so "restore the state after"
/// is exact; its second parent is the snapshot before it.
pub struct GitOperationLog {
    clock: fn() -> i64,
    /// Working tree of each running operation (by id): `step` and `finish` take only the record.
    running: std::sync::Mutex<std::collections::HashMap<String, std::path::PathBuf>>,
    last_id: std::sync::Mutex<(i64, u32)>,
}

impl Default for GitOperationLog {
    fn default() -> Self {
        Self::with_clock(crate::timemachine::unix_now)
    }
}

impl GitOperationLog {
    /// A log with its own clock (tests of retention give operations an age).
    pub fn with_clock(clock: fn() -> i64) -> Self {
        Self {
            clock,
            running: Default::default(),
            last_id: std::sync::Mutex::new((0, 0)),
        }
    }

    pub fn now(&self) -> i64 {
        (self.clock)()
    }

    /// A new operation id, unique in this process (and after the newest one in this log): the
    /// clock is read under the lock and never goes back, so two operations started at the same
    /// time in different repositories never share an id (`running` is keyed by it).
    fn next_id(&self, repo: &tk_git::Repo) -> Result<String, AppError> {
        let tip = log_tip(repo)?.map(|(_, op)| op.id);
        let mut last = self.last_id.lock().expect("not poisoned");
        let now = self.now().max(last.0);
        let tip_n = match tip.as_deref().and_then(|id| id.split_once('-')) {
            Some((t, n)) if t == now.to_string() => n.parse::<u32>().unwrap_or(0),
            _ => 0,
        };
        let n = if last.0 == now {
            last.1.max(tip_n) + 1
        } else {
            tip_n + 1
        };
        *last = (now, n);
        Ok(format!("{now}-{n}"))
    }

    /// Finishes `pending` in `worktree` (also after a restart, from a [`Recovery`]).
    fn finish_in(
        &self,
        worktree: &Path,
        mut pending: PendingOperation,
        summary: &str,
        interrupted: bool,
    ) -> Result<Operation, AppError> {
        // An error text can carry a path or a URL with a secret (product principle 4).
        let masked;
        let summary = if summary.starts_with("failed") {
            masked = crate::mask::mask_failure(worktree, summary);
            masked.as_str()
        } else {
            summary
        };
        let repo = crate::git::open(worktree)?;
        let settings = crate::timemachine::load_settings(worktree)?;
        let state = repo.capture_working_state(&tk_git::state::CaptureOptions {
            max_file_bytes: Some(settings.max_file_bytes),
        })?;
        let refs = repo.ref_state()?;
        let parked = crate::timemachine::parked_refs(&repo)?;
        let before = match &pending.snapshot {
            Some(r) => Some(crate::timemachine::read_record(&repo, r)?),
            None => None,
        };
        let (moves, files) = match &before {
            Some(b) => {
                let mut moves = ref_moves(&b.refs, &refs);
                if let Some(was) = &b.parked {
                    moves.extend(crate::timemachine::parked_moves(was, &parked));
                }
                (moves, changed_files(&repo, b, &state)?)
            }
            None => (Vec::new(), state.changed.clone()),
        };
        let mut op = Operation {
            id: pending.id.clone(),
            action: pending.start.action.clone(),
            summary: summary.to_owned(),
            time: self.now(),
            source: pending.start.source,
            actor: pending.start.actor.as_deref().and_then(clean_actor),
            worktree: pending.worktree.clone(),
            refs: moves,
            files,
            snapshot: pending.snapshot.clone(),
            kit_undo: std::mem::take(&mut pending.kit_undo),
            undoes: undoes_of(&pending),
            undoable: pending.snapshot.is_some(),
            interrupted,
            stale: None,
        };
        let json = serde_json::to_vec_pretty(&op)
            .map_err(|e| AppError::invalid(format!("cannot write the operation: {e}")))?;
        let mut entries = crate::timemachine::state_entries(&state, &refs, &parked);
        entries.push(tk_git::state::RecordEntry::Blob {
            name: OPERATION_FILE.into(),
            bytes: json,
        });
        let tree = repo.write_record_tree(&entries)?;
        let snapshot_commit = before.as_ref().map(|b| b.commit.clone());
        let message = format!("{}: {}", op.action, op.summary);
        // Another working tree may finish at the same moment: compare and swap, retry.
        let mut tries = 0;
        loop {
            let tip = log_tip(&repo)?.map(|(c, _)| c);
            // The first log commit has no parent (so `git log --first-parent` lists operations
            // only); its snapshot is kept by its own ref, which retention leaves while the
            // operation is kept.
            let parents: Vec<String> = match &tip {
                Some(t) => std::iter::once(t.clone())
                    .chain(snapshot_commit.clone())
                    .collect(),
                None => Vec::new(),
            };
            let commit = repo.write_record_commit(&tree, &parents, &message)?;
            crash_point("finish:commit");
            match repo.set_own_ref(OPLOG_REF, Some(&commit), tip.as_deref()) {
                Ok(()) => break,
                Err(_) if tries < 5 => tries += 1,
                Err(e) => return Err(e.into()),
            }
        }
        crash_point("finish:logged");
        remove_pending(&repo)?;
        self.running.lock().expect("not poisoned").remove(&op.id);
        op.stale = stale_of(worktree, &op);
        Ok(op)
    }

    /// Back or keep (see [`RecoveryChoice`]).
    fn resolve(
        &self,
        worktree: &Path,
        choice: RecoveryChoice,
    ) -> Result<Option<OperationResult>, AppError> {
        let repo = crate::git::open(worktree)?;
        let Some(pending) = read_pending(&repo)? else {
            return Ok(None);
        };
        if self.is_logged(&repo, &pending.id)? {
            remove_pending(&repo)?;
            return Ok(None);
        }
        clear_stale_locks(&repo, pending.time);
        let summary = pending.start.summary.clone();
        let snapshot = pending.snapshot.clone();
        let interrupted =
            self.finish_in(worktree, pending, &format!("interrupted: {summary}"), true)?;
        match choice {
            RecoveryChoice::Keep => Ok(Some(OperationResult {
                message: format!("Kept the state after the interrupted operation: {summary}"),
                operation: interrupted,
                reload: true,
                outcome: None,
            })),
            RecoveryChoice::Back => {
                let Some(snapshot) = snapshot else {
                    return Ok(Some(OperationResult {
                        message: "Nothing had changed yet.".into(),
                        operation: interrupted,
                        reload: false,
                        outcome: None,
                    }));
                };
                let start = OperationStart {
                    action: "restore".into(),
                    summary: format!("Back to the state before: {summary}"),
                    source: interrupted.source,
                    actor: interrupted.actor.clone(),
                    undoes: None,
                };
                let result =
                    crate::timemachine::restore_operation(self, worktree, start, &snapshot)?;
                Ok(Some(result))
            }
        }
    }

    fn is_logged(&self, repo: &tk_git::Repo, id: &str) -> Result<bool, AppError> {
        Ok(walk(repo, |op, _| op.id == id)?.is_some())
    }
}

/// What an `undo`/`redo` operation took back.
fn undoes_of(pending: &PendingOperation) -> Option<String> {
    pending.start.undoes.clone()
}

/// Why an undo of `op` would be refused now (strand B's `crate::undo::staleness`).
fn stale_of(worktree: &Path, op: &Operation) -> Option<String> {
    crate::undo::staleness(worktree, op).ok().flatten()
}

fn ref_moves(before: &tk_git::state::RefState, after: &tk_git::state::RefState) -> Vec<GitRefMove> {
    use tk_git::state::RefValue;
    let peel = |s: &tk_git::state::RefState, v: Option<&RefValue>| match v {
        Some(RefValue::Id(id)) => Some(id.clone()),
        Some(RefValue::Symbolic(n)) => match s.refs.get(n) {
            Some(RefValue::Id(id)) => Some(id.clone()),
            _ => None,
        },
        None => None,
    };
    let mut names: Vec<&String> = before.refs.keys().chain(after.refs.keys()).collect();
    names.sort();
    names.dedup();
    let mut out = Vec::new();
    if before.head_id() != after.head_id() || before.head != after.head {
        out.push(GitRefMove {
            name: "HEAD".into(),
            before: before.head_id().map(str::to_owned),
            after: after.head_id().map(str::to_owned),
        });
    }
    for n in names {
        let (b, a) = (before.refs.get(n), after.refs.get(n));
        if b != a {
            out.push(GitRefMove {
                name: n.clone(),
                before: peel(before, b),
                after: peel(after, a),
            });
        }
    }
    out
}

/// Working files that differ between the state before (a record) and after (a capture).
fn changed_files(
    repo: &tk_git::Repo,
    before: &crate::timemachine::Record,
    after: &tk_git::state::WorkingState,
) -> Result<Vec<String>, AppError> {
    if before.files == after.files {
        return Ok(Vec::new());
    }
    let mut candidates: std::collections::BTreeSet<String> = before
        .changed
        .iter()
        .chain(after.changed.iter())
        .cloned()
        .collect();
    let head_before = before.refs.head_id().map(str::to_owned);
    match (&head_before, &after.head) {
        (Some(b), Some(a)) if b != a => {
            for f in repo.changes(Some(b), a)? {
                candidates.insert(f.path);
                if let Some(from) = f.from {
                    candidates.insert(from);
                }
            }
        }
        (None, Some(rev)) | (Some(rev), None) => {
            for path in repo.tree_at(rev)?.files.into_keys() {
                candidates.insert(format!("/{path}"));
            }
        }
        _ => {}
    }
    let mut out = Vec::new();
    for p in candidates {
        let rel = p.trim_start_matches('/');
        if repo.record_entry(&before.files, rel)? != repo.record_entry(&after.files, rel)? {
            out.push(p);
        }
    }
    Ok(out)
}

fn pending_path(repo: &tk_git::Repo) -> std::path::PathBuf {
    repo.own_dir().join(PENDING_FILE)
}

/// The running (or interrupted) operation of this working tree.
pub fn read_pending(repo: &tk_git::Repo) -> Result<Option<PendingOperation>, AppError> {
    match std::fs::read(pending_path(repo)) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| AppError::invalid(format!("{PENDING_FILE} is damaged: {e}"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn write_pending(repo: &tk_git::Repo, pending: &PendingOperation) -> Result<(), AppError> {
    let path = pending_path(repo);
    std::fs::create_dir_all(path.parent().expect("has a parent"))?;
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(pending)
        .map_err(|e| AppError::invalid(format!("cannot write {PENDING_FILE}: {e}")))?;
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

fn remove_pending(repo: &tk_git::Repo) -> Result<(), AppError> {
    match std::fs::remove_file(pending_path(repo)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Lock files an ended process left (index, `HEAD`, refs) since the operation began: Git
/// refuses to work while they exist. Older ones are left alone (another program's).
fn clear_stale_locks(repo: &tk_git::Repo, since: i64) {
    let recent = |p: &Path| {
        std::fs::metadata(p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .is_some_and(|d| d.as_secs() as i64 >= since - 2)
    };
    let git_dir = repo.own_dir();
    let git_dir = git_dir.parent().expect("has a parent");
    let common = repo.own_common_dir();
    let common = common.parent().expect("has a parent");
    let mut locks = vec![
        git_dir.join("index.lock"),
        git_dir.join("HEAD.lock"),
        common.join("packed-refs.lock"),
    ];
    let mut stack = vec![common.join("refs")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "lock") {
                locks.push(p);
            }
        }
    }
    for l in locks {
        if l.exists() && recent(&l) {
            let _ = std::fs::remove_file(l);
        }
    }
}

/// The newest log commit and its operation.
fn log_tip(repo: &tk_git::Repo) -> Result<Option<(String, Operation)>, AppError> {
    let Some(tip) = repo
        .own_refs("oplog")?
        .into_iter()
        .find(|(n, _)| n == OPLOG_REF)
        .map(|(_, id)| id)
    else {
        return Ok(None);
    };
    Ok(Some((tip.clone(), read_operation(repo, &tip)?)))
}

/// The operation stored in a log commit.
pub fn read_operation(repo: &tk_git::Repo, commit: &str) -> Result<Operation, AppError> {
    let bytes = repo
        .record_blob(commit, OPERATION_FILE)?
        .ok_or_else(|| AppError::invalid(format!("the log commit {commit} has no operation")))?;
    serde_json::from_slice(&bytes)
        .map_err(|e| AppError::invalid(format!("the log commit {commit} is damaged: {e}")))
}

/// Walks the log from the newest commit along the first parent until `stop` says so; answers
/// the commit and operation it stopped at.
pub(crate) fn walk(
    repo: &tk_git::Repo,
    mut stop: impl FnMut(&Operation, &str) -> bool,
) -> Result<Option<(String, Operation)>, AppError> {
    let mut next = log_tip(repo)?.map(|(c, _)| c);
    while let Some(commit) = next {
        let op = read_operation(repo, &commit)?;
        if stop(&op, &commit) {
            return Ok(Some((commit, op)));
        }
        next = repo.commit_info(&commit)?.parents.into_iter().next();
    }
    Ok(None)
}

/// The log commits, newest first: (commit, operation, second parent = snapshot before).
pub(crate) fn log_commits(
    repo: &tk_git::Repo,
) -> Result<Vec<(String, Operation, Option<String>)>, AppError> {
    let mut out = Vec::new();
    let mut next = log_tip(repo)?.map(|(c, _)| c);
    while let Some(commit) = next {
        let op = read_operation(repo, &commit)?;
        let parents = repo.commit_info(&commit)?.parents;
        next = parents.first().cloned();
        out.push((commit, op, parents.get(1).cloned()));
    }
    Ok(out)
}

impl OperationLog for GitOperationLog {
    fn begin(&self, worktree: &Path, start: OperationStart) -> Result<PendingOperation, AppError> {
        let repo = crate::git::open(worktree)?;
        if read_pending(&repo)?.is_some() {
            return Err(AppError::Git {
                message: "Another operation is still running here or was interrupted. Answer the recovery first.".into(),
            });
        }
        let id = self.next_id(&repo)?;
        let snapshot = crate::timemachine::write_snapshot(
            &repo,
            worktree,
            crate::timemachine::SnapshotReason::BeforeAction,
            Some(&id),
            self.now(),
        )?;
        let pending = PendingOperation {
            id: id.clone(),
            start,
            time: self.now(),
            worktree: snapshot.worktree.clone(),
            snapshot: Some(snapshot.reference),
            kit_undo: Vec::new(),
        };
        write_pending(&repo, &pending)?;
        self.running
            .lock()
            .expect("not poisoned")
            .insert(id, worktree.to_path_buf());
        crash_point("begin");
        Ok(pending)
    }

    fn step(
        &self,
        pending: &mut PendingOperation,
        undo: Option<&GitUndoEntry>,
    ) -> Result<(), AppError> {
        let worktree = self.worktree_of(&pending.id)?;
        if let Some(u) = undo {
            pending.kit_undo.push(u.id.clone());
        }
        write_pending(&crate::git::open(&worktree)?, pending)?;
        crash_point("step");
        Ok(())
    }

    fn finish(&self, pending: PendingOperation, summary: &str) -> Result<Operation, AppError> {
        let worktree = self.worktree_of(&pending.id)?;
        self.finish_in(&worktree, pending, summary, false)
    }

    fn list(
        &self,
        worktree: &Path,
        before: Option<&str>,
        limit: u32,
    ) -> Result<Vec<Operation>, AppError> {
        let repo = crate::git::open(worktree)?;
        let segment = crate::timemachine::segment(&repo);
        let mut started = before.is_none();
        let mut out = Vec::new();
        walk(&repo, |op, _| {
            if !started {
                started = Some(op.id.as_str()) == before;
                return false;
            }
            if op.worktree == segment {
                out.push(op.clone());
            }
            out.len() >= limit as usize
        })?;
        for op in &mut out {
            op.stale = stale_of(worktree, op);
        }
        Ok(out)
    }

    fn get(&self, worktree: &Path, id: &str) -> Result<Option<Operation>, AppError> {
        let repo = crate::git::open(worktree)?;
        Ok(walk(&repo, |op, _| op.id == id)?.map(|(_, mut op)| {
            op.stale = stale_of(worktree, &op);
            op
        }))
    }

    fn recovery(&self, worktree: &Path) -> Result<Option<Recovery>, AppError> {
        let repo = crate::git::open(worktree)?;
        let Some(pending) = read_pending(&repo)? else {
            return Ok(None);
        };
        if self
            .running
            .lock()
            .expect("not poisoned")
            .contains_key(&pending.id)
        {
            // Still running in this process.
            return Ok(None);
        }
        if self.is_logged(&repo, &pending.id)? {
            // It ended after its log commit: only the clean-up was missing.
            remove_pending(&repo)?;
            return Ok(None);
        }
        let changed = match &pending.snapshot {
            Some(s) => crate::timemachine::differs_from(&repo, s)?,
            None => false,
        };
        Ok(Some(Recovery {
            id: pending.id,
            action: pending.start.action,
            summary: pending.start.summary,
            time: pending.time,
            snapshot: pending.snapshot,
            steps_done: pending.kit_undo.len() as u32,
            changed,
        }))
    }

    fn resolve_recovery(
        &self,
        worktree: &Path,
        choice: RecoveryChoice,
    ) -> Result<Option<OperationResult>, AppError> {
        self.resolve(worktree, choice)
    }
}

impl GitOperationLog {
    fn worktree_of(&self, id: &str) -> Result<std::path::PathBuf, AppError> {
        self.running
            .lock()
            .expect("not poisoned")
            .get(id)
            .cloned()
            .ok_or_else(|| AppError::invalid(format!("the operation {id} is not running")))
    }
}

/// A shared log is a log (the app hands one `Arc` to every service that records operations).
impl<T: OperationLog + ?Sized> OperationLog for std::sync::Arc<T> {
    fn begin(&self, worktree: &Path, start: OperationStart) -> Result<PendingOperation, AppError> {
        (**self).begin(worktree, start)
    }
    fn step(
        &self,
        pending: &mut PendingOperation,
        undo: Option<&GitUndoEntry>,
    ) -> Result<(), AppError> {
        (**self).step(pending, undo)
    }
    fn finish(&self, pending: PendingOperation, summary: &str) -> Result<Operation, AppError> {
        (**self).finish(pending, summary)
    }
    fn list(
        &self,
        worktree: &Path,
        before: Option<&str>,
        limit: u32,
    ) -> Result<Vec<Operation>, AppError> {
        (**self).list(worktree, before, limit)
    }
    fn get(&self, worktree: &Path, id: &str) -> Result<Option<Operation>, AppError> {
        (**self).get(worktree, id)
    }
    fn recovery(&self, worktree: &Path) -> Result<Option<Recovery>, AppError> {
        (**self).recovery(worktree)
    }
    fn resolve_recovery(
        &self,
        worktree: &Path,
        choice: RecoveryChoice,
    ) -> Result<Option<OperationResult>, AppError> {
        (**self).resolve_recovery(worktree, choice)
    }
}

/// The environment variable of [`crash_point`].
pub const CRASH_ENV: &str = "RPT_CRASH_AT";

/// A named step of an operation where the crash test (gate point A-5) ends the process: in
/// debug builds only, when `RPT_CRASH_AT` equals `step`, the process aborts on the spot (no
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
            "refs/repotailor/snapshots/main/1700000000-2"
        );
        assert_eq!(
            parked_ref("wt-review", "feature/x%y"),
            "refs/repotailor/parked/wt-review/feature%2Fx%25y"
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

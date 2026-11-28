// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The time machine (wave 2, strand A; interface only): snapshots of the working copy (on a
//! timer, before every operation, by hand), one timeline of operations and snapshots, restoring
//! any earlier point, retention. Layout in `crate::oplog` and docs/wellen/welle-2.md.
//!
//! A snapshot is the commit behind [`Snapshot::reference`], parent `HEAD` (none when unborn),
//! tree `files/` (the working files: `HEAD`'s tree with every changed, deleted and untracked,
//! not ignored file as it is on disk; files over [`TimeMachineSettings::max_file_bytes`] stay
//! out and are listed in [`Snapshot::skipped`]), `index/` (the index, stage 0), `refs` (the ref
//! state) and `snapshot.json` (the [`Snapshot`]). Taking one never changes `.git/index`, the
//! working files or anything outside `refs/repotailor/` and `.git/repotailor/`. Without a change
//! since the last snapshot of the working tree, the timer takes none.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::AppError;
use crate::dryrun::DryRun;
use crate::oplog::{Operation, OperationResult, Recovery, RecoveryChoice};

/// In the tree of a snapshot commit: the [`Snapshot`] as JSON.
pub const SNAPSHOT_FILE: &str = "snapshot.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SnapshotReason {
    /// Every few minutes ([`TimeMachineSettings::interval_minutes`]).
    Timer,
    /// Before an operation (always, also with the time machine off: the backup point).
    BeforeAction,
    /// The user asked for one.
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// `<unix>-<n>`, the last part of the ref.
    pub id: String,
    /// Full ref name (`refs/repotailor/snapshots/<worktree>/<id>`).
    pub reference: String,
    /// Unix seconds.
    pub time: i64,
    pub reason: SnapshotReason,
    /// `crate::oplog::worktree_segment` of its working tree.
    pub worktree: String,
    /// The snapshot commit.
    pub commit: String,
    /// The commit `HEAD` pointed to; `None` on an unborn branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    /// The branch `HEAD` was on (short name); `None`: detached or unborn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Files that differ from `HEAD` (repository-relative, leading `/`).
    pub files: Vec<String>,
    /// Files left out because they are larger than the limit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<String>,
    /// For `before-action`: the operation it was taken for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<String>,
}

/// One point of the timeline, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum TimelineEntry {
    Operation(Operation),
    Snapshot(Snapshot),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineQuery {
    /// Only points older than these Unix seconds; `None`: from the newest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<i64>,
    pub limit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelinePage {
    pub entries: Vec<TimelineEntry>,
    /// Older points follow.
    #[serde(default)]
    pub more: bool,
}

/// What to go back to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum RestorePoint {
    /// The working files, index and refs of a snapshot.
    Snapshot { id: String },
    /// The state after an operation, or with `before`, the state before it (its snapshot).
    Operation {
        id: String,
        #[serde(default)]
        before: bool,
    },
}

/// Per repository, in `.git/repotailor/config` (`[timeMachine]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeMachineSettings {
    /// Timer snapshots; snapshots before operations are always taken.
    pub enabled: bool,
    /// At least 1.
    pub interval_minutes: u32,
    /// Retention: older points, their snapshots and backup refs are removed.
    pub keep_days: u32,
    /// Larger files are not kept in snapshots.
    pub max_file_bytes: u64,
}

impl Default for TimeMachineSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            interval_minutes: 5,
            keep_days: 14,
            max_file_bytes: 10 * 1024 * 1024,
        }
    }
}

/// What the app, the CLI and the MCP server call (strand A).
pub trait TimeMachineService: Send + Sync {
    fn timeline(&self, worktree: &Path, query: &TimelineQuery) -> Result<TimelinePage, AppError>;
    /// A snapshot now (reason `manual`), also without changes since the last one.
    fn snapshot(&self, worktree: &Path) -> Result<Snapshot, AppError>;
    /// What restoring `point` would change (reads only).
    fn restore_plan(&self, worktree: &Path, point: &RestorePoint) -> Result<DryRun, AppError>;
    /// Restores `point` as an operation (snapshot before, undoable).
    fn restore(&self, worktree: &Path, point: &RestorePoint) -> Result<OperationResult, AppError>;
    fn settings(&self, worktree: &Path) -> Result<TimeMachineSettings, AppError>;
    fn set_settings(
        &self,
        worktree: &Path,
        settings: &TimeMachineSettings,
    ) -> Result<TimeMachineSettings, AppError>;
    fn recovery(&self, worktree: &Path) -> Result<Option<Recovery>, AppError>;
    fn resolve_recovery(
        &self,
        worktree: &Path,
        choice: RecoveryChoice,
    ) -> Result<Option<OperationResult>, AppError>;
    /// One working file (leading `/`) from now to `point`: the line diff of the restore preview
    /// (reads only).
    fn file_diff(
        &self,
        worktree: &Path,
        point: &RestorePoint,
        path: &str,
    ) -> Result<tk_git_types::GitDiff, AppError>;
}

// ---- the time machine (strand A) --------------------------------------------------------------

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use tk_git::Repo;
pub use tk_git::state::StateChange;
use tk_git::state::{CaptureOptions, RecordEntry, RefState, RefValue, StateTarget, WorkingState};
use tk_git_types::actions::GitRefMove;
use tk_git_types::graph::{GitGraphQuery, GitRef, GitRefKind};

use crate::oplog::{
    GitOperationLog, OPLOG_REF, OperationLog, OperationStart, REFS_FILE, SETTINGS_FILE,
    SNAPSHOT_PREFIX, crash_point, snapshot_ref, worktree_segment,
};

/// Unix seconds now.
pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// The process-wide operation log (the app, the CLI and the MCP server each have one).
pub fn operation_log() -> Arc<GitOperationLog> {
    static LOG: OnceLock<Arc<GitOperationLog>> = OnceLock::new();
    LOG.get_or_init(|| Arc::new(GitOperationLog::default()))
        .clone()
}

/// The ref segment of the working tree `repo` was opened in (`main`, `wt-<id>`).
pub fn segment(repo: &Repo) -> String {
    worktree_segment(repo.worktree_id().as_deref())
}

// ---- settings (`.git/repotailor/config`, Git's config format) ----------------------------------

const SECTION: &str = "timeMachine";

fn settings_path(repo: &Repo) -> std::path::PathBuf {
    repo.own_common_dir().join(SETTINGS_FILE)
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" | "1" | "" => Some(true),
        "false" | "no" | "off" | "0" => Some(false),
        _ => None,
    }
}

/// Splits a config file into the lines of `[section]` (case-insensitive name, no subsection)
/// and the rest, keeping the order of the rest.
fn split_section(text: &str, section: &str) -> (Vec<String>, Vec<String>) {
    let (mut inside, mut body, mut rest) = (false, Vec::new(), Vec::new());
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            let name = t
                .trim_start_matches('[')
                .split(']')
                .next()
                .unwrap_or("")
                .trim();
            inside = name.eq_ignore_ascii_case(section);
            if inside {
                continue;
            }
        }
        if inside {
            body.push(line.to_owned());
        } else {
            rest.push(line.to_owned());
        }
    }
    (body, rest)
}

/// The settings of the repository (defaults where the file says nothing).
pub fn load_settings(worktree: &Path) -> Result<TimeMachineSettings, AppError> {
    let repo = crate::git::open(worktree)?;
    let text = match std::fs::read_to_string(settings_path(&repo)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let mut s = TimeMachineSettings::default();
    for line in split_section(&text, SECTION).0 {
        let line = line.split(['#', ';']).next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once('=').or(Some((line, ""))) else {
            continue;
        };
        let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
        match key.as_str() {
            "enabled" => s.enabled = parse_bool(value).unwrap_or(s.enabled),
            "intervalminutes" => s.interval_minutes = value.parse().unwrap_or(s.interval_minutes),
            "keepdays" => s.keep_days = value.parse().unwrap_or(s.keep_days),
            "maxfilebytes" => s.max_file_bytes = value.parse().unwrap_or(s.max_file_bytes),
            _ => {}
        }
    }
    s.interval_minutes = s.interval_minutes.max(1);
    s.keep_days = s.keep_days.max(1);
    Ok(s)
}

/// Writes the `[timeMachine]` section; other sections (`[parking]`) stay as they are.
pub fn save_settings(
    worktree: &Path,
    settings: &TimeMachineSettings,
) -> Result<TimeMachineSettings, AppError> {
    if settings.interval_minutes < 1 {
        return Err(AppError::invalid("the interval is at least 1 minute"));
    }
    if settings.keep_days < 1 {
        return Err(AppError::invalid("points are kept at least 1 day"));
    }
    if settings.max_file_bytes < 1 {
        return Err(AppError::invalid("the size limit is at least 1 byte"));
    }
    let repo = crate::git::open(worktree)?;
    let path = settings_path(&repo);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let (_, rest) = split_section(&text, SECTION);
    let mut out = String::new();
    for line in &rest {
        if line.trim().is_empty() && out.is_empty() {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.push_str(&format!(
        "[{SECTION}]\n\tenabled = {}\n\tintervalMinutes = {}\n\tkeepDays = {}\n\tmaxFileBytes = {}\n",
        settings.enabled, settings.interval_minutes, settings.keep_days, settings.max_file_bytes
    ));
    std::fs::create_dir_all(path.parent().expect("has a parent"))?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, out)?;
    std::fs::rename(&tmp, &path)?;
    load_settings(worktree)
}

// ---- records: snapshots and log commits ------------------------------------------------------

/// A snapshot or log commit, read back.
#[derive(Debug, Clone)]
pub(crate) struct Record {
    pub commit: String,
    pub files: String,
    pub index: String,
    pub conflicts: Option<String>,
    pub merge: Option<String>,
    pub refs: RefState,
    pub skipped: Vec<String>,
    /// Paths that differed from `HEAD` (snapshots only).
    pub changed: Vec<String>,
    /// The parked changes of this working tree (`refs/repotailor/parked/<worktree>/…`, strand
    /// E) by full ref name; `None`: the record has no `parked` entry (left as they are).
    pub parked: Option<BTreeMap<String, String>>,
}

const SKIPPED_FILE: &str = "skipped";
const PARKED_FILE: &str = "parked";

/// The parked changes of the working tree of `repo` (`refs/repotailor/parked/<worktree>/…`):
/// they are RepoTailor's own refs, which the kit's `RefState` leaves out, so records keep them
/// next to it.
pub(crate) fn parked_refs(repo: &Repo) -> Result<BTreeMap<String, String>, AppError> {
    let seg = segment(repo);
    Ok(repo
        .own_refs(&format!("parked/{seg}/"))?
        .into_iter()
        .collect())
}

fn parked_text(parked: &BTreeMap<String, String>) -> String {
    parked.iter().map(|(n, id)| format!("{id} {n}\n")).collect()
}

fn parse_parked(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(id, n)| (n.to_owned(), id.to_owned()))
        .collect()
}

/// Ref moves from `from` to `to` (both by full name).
pub(crate) fn parked_moves(
    from: &BTreeMap<String, String>,
    to: &BTreeMap<String, String>,
) -> Vec<GitRefMove> {
    let names: BTreeSet<&String> = from.keys().chain(to.keys()).collect();
    names
        .into_iter()
        .filter(|n| from.get(*n) != to.get(*n))
        .map(|n| GitRefMove {
            name: n.clone(),
            before: from.get(n).cloned(),
            after: to.get(n).cloned(),
        })
        .collect()
}

/// The tree entries of a captured state: `files/`, `index/`, `conflicts/`, `merge/`, `refs`,
/// `parked`, `skipped`.
pub(crate) fn state_entries(
    state: &WorkingState,
    refs: &RefState,
    parked: &BTreeMap<String, String>,
) -> Vec<RecordEntry> {
    let mut out = vec![
        RecordEntry::Blob {
            name: PARKED_FILE.into(),
            bytes: parked_text(parked).into_bytes(),
        },
        RecordEntry::Tree {
            name: "files".into(),
            id: state.files.clone(),
        },
        RecordEntry::Tree {
            name: "index".into(),
            id: state.index.clone(),
        },
        RecordEntry::Blob {
            name: REFS_FILE.into(),
            bytes: refs.to_text().into_bytes(),
        },
    ];
    if let Some(c) = &state.conflicts {
        out.push(RecordEntry::Tree {
            name: "conflicts".into(),
            id: c.clone(),
        });
    }
    if let Some(m) = &state.merge {
        out.push(RecordEntry::Tree {
            name: "merge".into(),
            id: m.clone(),
        });
    }
    if !state.skipped.is_empty() {
        out.push(RecordEntry::Blob {
            name: SKIPPED_FILE.into(),
            bytes: state.skipped.join("\n").into_bytes(),
        });
    }
    out
}

fn tree_entry(repo: &Repo, commit: &str, name: &str) -> Result<Option<String>, AppError> {
    Ok(repo
        .record_entry(commit, name)?
        .filter(|(_, tree)| *tree)
        .map(|(id, _)| id))
}

/// Reads a record: a ref name (`refs/…`) or a commit id.
pub(crate) fn read_record(repo: &Repo, name: &str) -> Result<Record, AppError> {
    let commit = if name.starts_with("refs/") {
        repo.rev_parse(name)
            .map_err(|_| AppError::not_found(format!("the point {name} no longer exists")))?
    } else {
        name.to_owned()
    };
    let missing = || AppError::invalid(format!("{commit} is not a time machine point"));
    let files = tree_entry(repo, &commit, "files")?.ok_or_else(missing)?;
    let index = tree_entry(repo, &commit, "index")?.ok_or_else(missing)?;
    let refs_text = repo.record_blob(&commit, REFS_FILE)?.ok_or_else(missing)?;
    let refs = RefState::parse(&String::from_utf8_lossy(&refs_text))?;
    let snapshot: Option<Snapshot> = repo
        .record_blob(&commit, SNAPSHOT_FILE)?
        .and_then(|b| serde_json::from_slice(&b).ok());
    let (skipped, changed) = match snapshot {
        Some(s) => (s.skipped, s.files),
        None => (
            repo.record_blob(&commit, SKIPPED_FILE)?
                .map(|b| {
                    String::from_utf8_lossy(&b)
                        .lines()
                        .filter(|l| !l.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            Vec::new(),
        ),
    };
    Ok(Record {
        files,
        index,
        conflicts: tree_entry(repo, &commit, "conflicts")?,
        merge: tree_entry(repo, &commit, "merge")?,
        refs,
        skipped,
        changed,
        parked: repo
            .record_blob(&commit, PARKED_FILE)?
            .map(|b| parse_parked(&String::from_utf8_lossy(&b))),
        commit,
    })
}

fn target_of(record: &Record, also_keep: &[String]) -> StateTarget {
    let mut keep: BTreeSet<String> = record.skipped.iter().cloned().collect();
    keep.extend(also_keep.iter().cloned());
    StateTarget {
        refs: Some(record.refs.clone()),
        files: record.files.clone(),
        index: record.index.clone(),
        conflicts: record.conflicts.clone(),
        merge: record.merge.clone(),
        keep: keep.into_iter().collect(),
    }
}

fn snapshot_id_parts(id: &str) -> (i64, u32) {
    let (t, n) = id.split_once('-').unwrap_or((id, "0"));
    (t.parse().unwrap_or(0), n.parse().unwrap_or(0))
}

/// Writes a snapshot of the working tree of `repo` now (`now`: its time).
pub fn write_snapshot(
    repo: &Repo,
    worktree: &Path,
    reason: SnapshotReason,
    operation: Option<&str>,
    now: i64,
) -> Result<Snapshot, AppError> {
    let settings = load_settings(worktree)?;
    let state = repo.capture_working_state(&CaptureOptions {
        max_file_bytes: Some(settings.max_file_bytes),
    })?;
    let refs = repo.ref_state()?;
    let parked = parked_refs(repo)?;
    build_snapshot(repo, &state, &refs, &parked, reason, operation, now)
}

#[allow(clippy::too_many_arguments)]
fn build_snapshot(
    repo: &Repo,
    state: &WorkingState,
    refs: &RefState,
    parked: &BTreeMap<String, String>,
    reason: SnapshotReason,
    operation: Option<&str>,
    now: i64,
) -> Result<Snapshot, AppError> {
    let seg = segment(repo);
    let taken: BTreeSet<String> = repo
        .own_refs(&format!("snapshots/{seg}/"))?
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    let branch = match (&state.head, refs.head_branch()) {
        (Some(_), Some(b)) => b.strip_prefix("refs/heads/").map(str::to_owned),
        _ => None,
    };
    let mut n = 1;
    loop {
        let reference = snapshot_ref(&seg, now, n);
        if taken.contains(&reference) {
            n += 1;
            continue;
        }
        let mut snap = Snapshot {
            id: format!("{now}-{n}"),
            reference: reference.clone(),
            time: now,
            reason,
            worktree: seg.clone(),
            commit: String::new(),
            head: state.head.clone(),
            branch: branch.clone(),
            files: state.changed.clone(),
            skipped: state.skipped.clone(),
            operation: operation.map(str::to_owned),
        };
        let mut entries = state_entries(state, refs, parked);
        entries.push(RecordEntry::Blob {
            name: SNAPSHOT_FILE.into(),
            bytes: serde_json::to_vec_pretty(&snap)
                .map_err(|e| AppError::invalid(format!("cannot write a snapshot: {e}")))?,
        });
        let tree = repo.write_record_tree(&entries)?;
        // `HEAD`, then the parked changes: a snapshot keeps them reachable, so dropping them
        // (strand E) and `git gc` cannot lose what a restore brings back.
        let mut parents: Vec<String> = state.head.iter().cloned().collect();
        for id in parked.values() {
            if !parents.contains(id) {
                parents.push(id.clone());
            }
        }
        let message = format!("snapshot {} ({})", snap.id, reason_word(reason));
        let commit = repo.write_record_commit(&tree, &parents, &message)?;
        match repo.set_own_ref(&reference, Some(&commit), None) {
            Ok(()) => {
                snap.commit = commit;
                return Ok(snap);
            }
            Err(_) if n < 1000 => n += 1,
            Err(e) => return Err(e.into()),
        }
    }
}

fn reason_word(reason: SnapshotReason) -> &'static str {
    match reason {
        SnapshotReason::Timer => "timer",
        SnapshotReason::BeforeAction => "before an action",
        SnapshotReason::Manual => "by hand",
    }
}

/// The snapshots of this working tree, newest first.
pub fn snapshots(worktree: &Path) -> Result<Vec<Snapshot>, AppError> {
    let repo = crate::git::open(worktree)?;
    snapshots_of(&repo, &segment(&repo))
}

fn snapshots_of(repo: &Repo, seg: &str) -> Result<Vec<Snapshot>, AppError> {
    let mut out = Vec::new();
    for (reference, commit) in repo.own_refs(&format!("snapshots/{seg}/"))? {
        let Some(bytes) = repo.record_blob(&commit, SNAPSHOT_FILE)? else {
            continue;
        };
        let Ok(mut s) = serde_json::from_slice::<Snapshot>(&bytes) else {
            continue;
        };
        s.commit = commit;
        s.reference = reference;
        out.push(s);
    }
    out.sort_by_key(|s| std::cmp::Reverse(snapshot_id_parts(&s.id)));
    Ok(out)
}

/// The timer's snapshot: when the time machine is on, the newest point of this working tree
/// is at least the interval old and something changed since (working files, index, refs).
pub fn timer_snapshot(worktree: &Path, now: i64) -> Result<Option<Snapshot>, AppError> {
    let settings = load_settings(worktree)?;
    if !settings.enabled {
        return Ok(None);
    }
    let repo = crate::git::open(worktree)?;
    if crate::oplog::read_pending(&repo)?.is_some() {
        return Ok(None);
    }
    let latest = snapshots_of(&repo, &segment(&repo))?.into_iter().next();
    if let Some(l) = &latest
        && now - l.time < i64::from(settings.interval_minutes) * 60
    {
        return Ok(None);
    }
    let state = repo.capture_working_state(&CaptureOptions {
        max_file_bytes: Some(settings.max_file_bytes),
    })?;
    let refs = repo.ref_state()?;
    let parked = parked_refs(&repo)?;
    if let Some(l) = &latest {
        let r = read_record(&repo, &l.commit)?;
        if r.files == state.files
            && r.index == state.index
            && r.conflicts == state.conflicts
            && r.merge == state.merge
            && r.refs == refs
            && r.parked.as_ref() == Some(&parked)
        {
            return Ok(None);
        }
    }
    build_snapshot(
        &repo,
        &state,
        &refs,
        &parked,
        SnapshotReason::Timer,
        None,
        now,
    )
    .map(Some)
}

/// Whether the repository differs from the record `name` now (reads only).
pub(crate) fn differs_from(repo: &Repo, name: &str) -> Result<bool, AppError> {
    let record = read_record(repo, name)?;
    let p = repo.state_preview(&target_of(&record, &[]))?;
    let parked_moved = record
        .parked
        .as_ref()
        .is_some_and(|want| parked_refs(repo).is_ok_and(|now| &now != want));
    Ok(!p.refs.is_empty()
        || p.head.is_some()
        || !p.files.is_empty()
        || p.index
        || p.merge
        || parked_moved)
}

/// Sets refs, `HEAD`, index, conflict stages, merge files and working files to the record
/// `target` (a snapshot ref or a log commit id), expecting the repository to be as the record
/// `expected` says (normally the snapshot the running operation's `begin` just took). Refuses
/// and changes nothing when a ref moved or a file to change was edited since. Has no
/// `begin`/`finish` of its own: call it inside an operation. The parked changes of this
/// working tree (strand E) are set too, after the rest, each with its expected value; their
/// moves are part of `StateChange::refs`.
pub fn restore_state(
    worktree: &Path,
    target: &str,
    expected: &str,
) -> Result<StateChange, AppError> {
    let repo = crate::git::open(worktree)?;
    let t = read_record(&repo, target)?;
    let e = read_record(&repo, expected)?;
    let now_parked = parked_refs(&repo)?;
    let parked = match (&t.parked, &e.parked) {
        (Some(want), Some(was)) => {
            if &now_parked != was {
                return Err(AppError::invalid(
                    "parked changes were changed since; nothing was restored",
                ));
            }
            parked_moves(&now_parked, want)
        }
        (Some(want), None) => parked_moves(&now_parked, want),
        (None, _) => Vec::new(),
    };
    crash_point("restore:before");
    let mut change = repo.set_state(
        &target_of(&t, &e.skipped),
        &tk_git::state::StateExpected {
            refs: Some(e.refs.clone()),
            files: e.files.clone(),
        },
    )?;
    for m in parked {
        if m.after.as_deref().is_some_and(|id| !repo.has_object(id)) {
            change.missing.push(m.name.clone());
            continue;
        }
        repo.set_own_ref(&m.name, m.after.as_deref(), m.before.as_deref())?;
        change.refs.push(m);
    }
    crash_point("restore:after");
    Ok(change)
}

/// Restores the record `target` as its own operation (snapshot before, log entry, undoable).
pub(crate) fn restore_operation(
    log: &dyn OperationLog,
    worktree: &Path,
    start: OperationStart,
    target: &str,
) -> Result<OperationResult, AppError> {
    let summary = start.summary.clone();
    let pending = log.begin(worktree, start)?;
    let expected = pending
        .snapshot
        .clone()
        .ok_or_else(|| AppError::invalid("the operation has no snapshot"))?;
    match restore_state(worktree, target, &expected) {
        Ok(change) => {
            let mut parts = Vec::new();
            if !change.files.is_empty() {
                parts.push(plural(change.files.len(), "file"));
            }
            let moved = change.refs.iter().filter(|m| m.name != "HEAD").count();
            if moved > 0 {
                parts.push(plural(moved, "ref"));
            }
            let done = if parts.is_empty() {
                summary.clone()
            } else {
                format!("{summary} ({})", parts.join(", "))
            };
            let operation = log.finish(pending, &done)?;
            Ok(OperationResult {
                message: done,
                operation,
                reload: true,
                outcome: None,
            })
        }
        Err(e) => {
            let _ = log.finish(pending, &format!("failed: {e}"));
            Err(e)
        }
    }
}

fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else {
        format!("{n} {word}s")
    }
}

/// The record of a restore point in this working tree (a ref name or commit id) and how to
/// name it.
fn resolve_point(repo: &Repo, point: &RestorePoint) -> Result<(String, String), AppError> {
    let seg = segment(repo);
    match point {
        RestorePoint::Snapshot { id } => {
            let reference = format!("{SNAPSHOT_PREFIX}{seg}/{id}");
            let snap = snapshots_of(repo, &seg)?
                .into_iter()
                .find(|s| &s.id == id)
                .ok_or_else(|| {
                    AppError::not_found(format!("the snapshot {id} no longer exists"))
                })?;
            Ok((
                reference,
                format!("Restore the snapshot of {}", when(snap.time)),
            ))
        }
        RestorePoint::Operation { id, before } => {
            let (commit, op, snap) = crate::oplog::log_commits(repo)?
                .into_iter()
                .find(|(_, op, _)| &op.id == id && op.worktree == seg)
                .ok_or_else(|| {
                    AppError::not_found(format!("the operation {id} is not in the log"))
                })?;
            if *before {
                let snap = snap.or(op.snapshot.clone()).ok_or_else(|| {
                    AppError::not_found("the state before this operation was not kept")
                })?;
                Ok((snap, format!("Restore the state before \"{}\"", op.summary)))
            } else {
                Ok((
                    commit,
                    format!("Restore the state after \"{}\"", op.summary),
                ))
            }
        }
    }
}

/// A point in time in words (UTC, the UI shows local time from the number).
fn when(unix: i64) -> String {
    let days = unix.div_euclid(86_400);
    let secs = unix.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        secs / 3600,
        (secs % 3600) / 60
    )
}

/// Files currently over the size limit (they are never touched by a restore).
fn large_files(repo: &Repo, max: u64) -> Result<Vec<String>, AppError> {
    let mut out = Vec::new();
    for f in repo.status()?.files {
        let path = repo.workdir().join(&f.path);
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() > max) {
            out.push(format!("/{}", f.path));
        }
    }
    Ok(out)
}

/// The graph as it would be after setting `refs`: the commits around the target's tips, the
/// labels of the target.
fn graph_after(
    repo: &Repo,
    refs: &RefState,
) -> Result<tk_git_types::graph::GitGraphPage, AppError> {
    let peel = |id: &str| repo.commit_info(id).ok().map(|c| c.oid);
    let mut targets: BTreeMap<String, String> = BTreeMap::new();
    for (name, value) in &refs.refs {
        if let RefValue::Id(id) = value
            && (name.starts_with("refs/heads/")
                || name.starts_with("refs/remotes/")
                || name.starts_with("refs/tags/"))
            && let Some(c) = peel(id)
        {
            targets.insert(name.clone(), c);
        }
    }
    let head = refs.head_id().and_then(peel);
    let mut tips: Vec<String> = targets.values().cloned().chain(head.clone()).collect();
    tips.sort();
    tips.dedup();
    if tips.is_empty() {
        return Ok(Default::default());
    }
    let mut page = repo.commit_graph(&GitGraphQuery {
        skip: 0,
        limit: 60,
        refs: Some(tips),
    })?;
    let current = refs.head_branch();
    let mut labels: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut list = Vec::new();
    for (full, target) in &targets {
        labels
            .entry(target.as_str())
            .or_default()
            .push(full.clone());
        let (kind, name) = if let Some(n) = full.strip_prefix("refs/heads/") {
            (GitRefKind::Local, n)
        } else if let Some(n) = full.strip_prefix("refs/remotes/") {
            (GitRefKind::Remote, n)
        } else {
            (
                GitRefKind::Tag,
                full.strip_prefix("refs/tags/").unwrap_or(full),
            )
        };
        list.push(GitRef {
            full: full.clone(),
            name: name.to_owned(),
            kind,
            target: target.clone(),
            current: current == Some(full.as_str()),
            upstream: None,
            ahead: 0,
            behind: 0,
            message: None,
        });
    }
    for c in &mut page.commits {
        c.refs = labels
            .get(c.commit.oid.as_str())
            .cloned()
            .unwrap_or_default();
    }
    page.refs = list;
    page.head = head;
    page.detached = current.is_none();
    Ok(page)
}

/// The time machine of the app, the CLI and the MCP server (product principle 6).
pub struct GitTimeMachine {
    log: Arc<GitOperationLog>,
}

impl Default for GitTimeMachine {
    fn default() -> Self {
        Self::new(operation_log())
    }
}

impl GitTimeMachine {
    pub fn new(log: Arc<GitOperationLog>) -> Self {
        Self { log }
    }
}

impl TimeMachineService for GitTimeMachine {
    fn timeline(&self, worktree: &Path, query: &TimelineQuery) -> Result<TimelinePage, AppError> {
        let mut entries: Vec<TimelineEntry> = self
            .log
            .list(worktree, None, u32::MAX)?
            .into_iter()
            .map(TimelineEntry::Operation)
            .chain(
                snapshots(worktree)?
                    .into_iter()
                    .map(TimelineEntry::Snapshot),
            )
            .filter(|e| query.before.is_none_or(|b| time_of(e) < b))
            .collect();
        // Newest first; within one second an operation after the snapshot taken for it.
        entries.sort_by_key(|e| {
            std::cmp::Reverse((
                time_of(e),
                matches!(e, TimelineEntry::Operation(_)),
                match e {
                    TimelineEntry::Snapshot(s) => snapshot_id_parts(&s.id).1,
                    TimelineEntry::Operation(o) => snapshot_id_parts(&o.id).1,
                },
            ))
        });
        let limit = query.limit.max(1) as usize;
        let more = entries.len() > limit;
        entries.truncate(limit);
        Ok(TimelinePage { entries, more })
    }

    fn snapshot(&self, worktree: &Path) -> Result<Snapshot, AppError> {
        let repo = crate::git::open(worktree)?;
        write_snapshot(
            &repo,
            worktree,
            SnapshotReason::Manual,
            None,
            self.log.now(),
        )
    }

    fn restore_plan(&self, worktree: &Path, point: &RestorePoint) -> Result<DryRun, AppError> {
        let repo = crate::git::open(worktree)?;
        let (name, summary) = resolve_point(&repo, point)?;
        let record = read_record(&repo, &name)?;
        let settings = load_settings(worktree)?;
        let large = large_files(&repo, settings.max_file_bytes)?;
        let target = target_of(&record, &large);
        let mut change = repo.state_preview(&target)?;
        if let Some(want) = &record.parked {
            change.refs.extend(parked_moves(&parked_refs(&repo)?, want));
        }
        let mut warnings = Vec::new();
        for m in &change.missing {
            warnings.push(format!("{m} no longer exists and is left as it is."));
        }
        for k in &target.keep {
            warnings.push(format!(
                "{k} is too large for the time machine and is left as it is."
            ));
        }
        if record.refs.refs.get("refs/stash") != repo.ref_state()?.refs.get("refs/stash") {
            warnings.push("The stash list is left as it is.".into());
        }
        if let Some((before, after)) = &change.head {
            warnings.push(format!(
                "HEAD moves from {} to {}.",
                before.trim_start_matches("ref: "),
                after.trim_start_matches("ref: ")
            ));
        }
        let kept: BTreeSet<&str> = record
            .refs
            .refs
            .values()
            .filter_map(|v| match v {
                RefValue::Id(id) => Some(id.as_str()),
                RefValue::Symbolic(_) => None,
            })
            .collect();
        let left_behind: Vec<String> = change
            .refs
            .iter()
            .filter(|m| m.name != "HEAD")
            .filter_map(|m| m.before.clone())
            .filter(|b| !kept.contains(b.as_str()))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let nothing =
            change.refs.is_empty() && change.files.is_empty() && !change.index && !change.merge;
        Ok(DryRun {
            id: String::new(),
            summary: if nothing {
                format!("{summary}: nothing would change")
            } else {
                summary
            },
            plan: None,
            graph: graph_after(&repo, &record.refs)?,
            refs: change.refs,
            left_behind,
            files: change.files,
            conflicts: Vec::new(),
            warnings,
            blocked: None,
            exact: true,
        })
    }

    fn restore(&self, worktree: &Path, point: &RestorePoint) -> Result<OperationResult, AppError> {
        let repo = crate::git::open(worktree)?;
        let (name, summary) = resolve_point(&repo, point)?;
        let start = OperationStart {
            action: "restore".into(),
            summary,
            source: crate::oplog::OperationSource::current(),
            actor: crate::oplog::current_actor(),
            undoes: None,
        };
        restore_operation(self.log.as_ref(), worktree, start, &name)
    }

    fn settings(&self, worktree: &Path) -> Result<TimeMachineSettings, AppError> {
        load_settings(worktree)
    }

    fn set_settings(
        &self,
        worktree: &Path,
        settings: &TimeMachineSettings,
    ) -> Result<TimeMachineSettings, AppError> {
        save_settings(worktree, settings)
    }

    fn recovery(&self, worktree: &Path) -> Result<Option<Recovery>, AppError> {
        self.log.recovery(worktree)
    }

    fn resolve_recovery(
        &self,
        worktree: &Path,
        choice: RecoveryChoice,
    ) -> Result<Option<OperationResult>, AppError> {
        self.log.resolve_recovery(worktree, choice)
    }

    fn file_diff(
        &self,
        worktree: &Path,
        point: &RestorePoint,
        path: &str,
    ) -> Result<tk_git_types::GitDiff, AppError> {
        let repo = crate::git::open(worktree)?;
        let (name, _) = resolve_point(&repo, point)?;
        let record = read_record(&repo, &name)?;
        Ok(repo.state_file_diff(&record.files, path)?)
    }
}

fn time_of(e: &TimelineEntry) -> i64 {
    match e {
        TimelineEntry::Operation(o) => o.time,
        TimelineEntry::Snapshot(s) => s.time,
    }
}

// ---- retention -------------------------------------------------------------------------------

/// What [`prune`] removed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pruned {
    pub snapshots: u32,
    pub backups: u32,
    pub operations: u32,
}

/// Removes what is older than `keep_days` at `now`: snapshots (the newest of each working tree
/// always stays), backup refs and log entries; the log is re-linked at the boundary (the ids in
/// `operation.json` stay). Never while an operation runs in this working tree.
pub fn prune(worktree: &Path, keep_days: u32, now: i64) -> Result<Pruned, AppError> {
    let repo = crate::git::open(worktree)?;
    let mut done = Pruned::default();
    if crate::oplog::read_pending(&repo)?.is_some() {
        return Ok(done);
    }
    let cutoff = now - i64::from(keep_days.max(1)) * 86_400;

    let mut by_tree: BTreeMap<String, Vec<(i64, u32, String, String)>> = BTreeMap::new();
    for (name, id) in repo.own_refs("snapshots/")? {
        let rest = name.trim_start_matches(SNAPSHOT_PREFIX);
        let Some((seg, sid)) = rest.split_once('/') else {
            continue;
        };
        let (t, n) = snapshot_id_parts(sid);
        by_tree
            .entry(seg.to_owned())
            .or_default()
            .push((t, n, name, id));
    }
    let commits = crate::oplog::log_commits(&repo)?;
    let held: BTreeSet<String> = commits
        .iter()
        .filter(|(_, op, _)| op.time >= cutoff)
        .filter_map(|(_, op, _)| op.snapshot.clone())
        .collect();
    for (_, mut list) in by_tree {
        list.sort();
        list.pop(); // the newest stays
        for (t, _, name, id) in list {
            if t < cutoff && !held.contains(&name) {
                repo.set_own_ref(&name, None, Some(&id))?;
                done.snapshots += 1;
            }
        }
    }

    let backup = format!("refs/{}/backup/", crate::git::NAMESPACE.name());
    for (name, id) in repo.own_refs("backup/")? {
        let t: i64 = name
            .trim_start_matches(&backup)
            .split('/')
            .next()
            .and_then(|t| t.parse().ok())
            .unwrap_or(i64::MAX);
        if t < cutoff {
            repo.set_own_ref(&name, None, Some(&id))?;
            done.backups += 1;
        }
    }

    let keep: Vec<_> = commits
        .iter()
        .take_while(|(_, op, _)| op.time >= cutoff)
        .collect();
    if keep.len() < commits.len() {
        let old_tip = commits.first().map(|(c, _, _)| c.clone());
        done.operations = (commits.len() - keep.len()) as u32;
        let mut prev: Option<String> = None;
        for (commit, _, snap) in keep.iter().rev() {
            let info = repo.commit_info(commit)?;
            // The oldest kept commit becomes the first (no parent, see `finish`).
            let parents: Vec<String> = match &prev {
                Some(p) => std::iter::once(p.clone()).chain(snap.clone()).collect(),
                None => Vec::new(),
            };
            prev = Some(repo.write_record_commit(&info.tree, &parents, &info.message)?);
        }
        repo.set_own_ref(OPLOG_REF, prev.as_deref(), old_tip.as_deref())?;
    }
    Ok(done)
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Switching branches without a stash (wave 2, strand E).
//!
//! Switching away from a branch with local changes parks them under
//! `crate::oplog::parked_ref(worktree, branch)`, a commit shaped like a `git stash` entry (tree =
//! the working files, parents `HEAD` and a commit of the index), so `git stash show -p <ref>`
//! and `git stash apply <ref>` read it. The target is checked out clean; coming back brings
//! the parked changes back: exactly when the branch has not moved, three-way like
//! `git stash apply` when it has. On a conflict the parked changes stay untouched, the working
//! copy stays clean and the user is told which files. The whole switch is one operation in the
//! operation log with one undo. `[parking] enabled = false` in `.git/repotailor/config` keeps
//! the behaviour of wave 1 (a switch with changes in the way is blocked).
//!
//! The seams in `crate::sync::Writer` call [`adjust_plan`] and [`intercept`].
//!
//! How it is built (all of it is Git: `git stash show -p <ref>` reads a parked state):
//!
//! - Parking is the kit's `stash` action, so the working files (changed, deleted, new) and the
//!   index are captured as Git captures them and the working copy matches `HEAD` afterwards. The
//!   new stash entry is then moved to the parked ref and removed from `git stash list`.
//! - Bringing back puts the parked commit on top of the stash list for the length of one kit
//!   `unstash` (a three-way merge when the branch moved, like `git stash apply`), which removes
//!   it again; when the branch has not moved the index is set to what it was (`--index`).
//! - Conflicts are found before anything is written (an in-memory tree merge), so the parked
//!   changes stay untouched and the working copy clean.
//! - Every step that is a kit action is journaled by the kit; what is not (the parked refs, the
//!   index) is kept in `.git/repotailor/parking/<operation id>.json`, which [`GitParking::undo_operation`]
//!   uses to take the whole operation back (invariant 2).
//! - Only one parked state per branch and working tree exists: leaving a branch whose parked
//!   changes were not brought back yet is refused, in plain words, until they are brought back
//!   or dropped.
//!
//! Until the kit's state API (`w2/state`) is tagged this module uses gitoxide directly for the
//! few things the kit keeps private (refs, index, tree merge); it moves over then.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gix::ObjectId;
use gix::merge::tree::TreatAsUnresolved;
use gix::refs::transaction::{Change, LogChange, PreviousValue, RefEdit, RefLog};
use gix::refs::{FullName, Target};
use serde::{Deserialize, Serialize};
use tk_git::Repo;
use tk_git_types::actions::{
    GitAction, GitActionResult, GitBlock, GitBlockReason, GitPlan, GitRefMove, GitUndoEntry,
};

use crate::AppError;
use crate::oplog::{Operation, PendingOperation};
use crate::oplog::{
    OperationLog, OperationResult, OperationSource, OperationStart, PARKED_PREFIX, SETTINGS_FILE,
    parked_branch, parked_ref, worktree_segment,
};
use crate::sync::Writer;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParkedChanges {
    /// Short branch name.
    pub branch: String,
    /// `crate::oplog::worktree_segment` of its working tree.
    pub worktree: String,
    /// Full ref name.
    pub reference: String,
    /// The stash-shaped commit.
    pub commit: String,
    /// The branch's commit when it was parked.
    pub base: String,
    /// Unix seconds.
    pub time: i64,
    /// Parked files (repository-relative, leading `/`).
    pub files: Vec<String>,
    /// The branch no longer exists (the parked changes can still be brought back).
    #[serde(default)]
    pub orphaned: bool,
}

/// Per repository, in `.git/repotailor/config` (`[parking]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParkingSettings {
    pub enabled: bool,
}

impl Default for ParkingSettings {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwitchOutcome {
    pub result: OperationResult,
    /// What was parked on the branch left behind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parked: Option<ParkedChanges>,
    /// What was brought back on the target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restored: Option<ParkedChanges>,
    /// Bringing back would conflict in these files: the parked changes stay parked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<String>,
}

/// What the app, the CLI and the MCP server call (strand E). Not `Send + Sync`: an implementation
/// works on a `crate::sync::Writer`, which is built per call.
pub trait ParkingService {
    fn parked(&self, worktree: &Path) -> Result<Vec<ParkedChanges>, AppError>;
    /// Switches to `target` (as the kit's `switch`), parking and bringing back as above.
    fn switch(&self, worktree: &Path, target: &str) -> Result<SwitchOutcome, AppError>;
    /// Brings the changes parked for `branch` back into the working copy now.
    fn unpark(&self, worktree: &Path, branch: &str) -> Result<OperationResult, AppError>;
    /// Removes the parked changes of `branch`, after a snapshot that keeps them.
    fn drop_parked(&self, worktree: &Path, branch: &str) -> Result<Vec<ParkedChanges>, AppError>;
    fn settings(&self, worktree: &Path) -> Result<ParkingSettings, AppError>;
    fn set_settings(
        &self,
        worktree: &Path,
        settings: &ParkingSettings,
    ) -> Result<ParkingSettings, AppError>;
}

// ---- the operation log the seams record in -----------------------------------------------------

static LOG: Mutex<Option<Arc<dyn OperationLog>>> = Mutex::new(None);

/// Installs the operation log the seams ([`intercept`]) record in (the app, once, with the real
/// log of strand A). Without one, an operation is run and returned but not stored.
pub fn set_operation_log(log: Option<Arc<dyn OperationLog>>) {
    *LOG.lock().unwrap_or_else(|e| e.into_inner()) = log;
}

/// The installed log, or one that remembers nothing.
pub fn operation_log() -> Arc<dyn OperationLog> {
    LOG.lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_else(|| Arc::new(Unrecorded))
}

/// The log used before strand A's lands: remembers nothing.
struct Unrecorded;

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

impl OperationLog for Unrecorded {
    fn begin(&self, worktree: &Path, start: OperationStart) -> Result<PendingOperation, AppError> {
        static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let t = now();
        let _ = worktree;
        Ok(PendingOperation {
            id: format!("{t}-{n}"),
            start,
            time: t,
            worktree: String::new(),
            snapshot: None,
            kit_undo: Vec::new(),
        })
    }
    fn step(
        &self,
        pending: &mut PendingOperation,
        undo: Option<&GitUndoEntry>,
    ) -> Result<(), AppError> {
        if let Some(u) = undo {
            pending.kit_undo.push(u.id.clone());
        }
        Ok(())
    }
    fn finish(&self, pending: PendingOperation, summary: &str) -> Result<Operation, AppError> {
        Ok(Operation {
            id: pending.id,
            action: pending.start.action,
            summary: summary.to_owned(),
            time: now(),
            source: pending.start.source,
            actor: pending.start.actor,
            worktree: pending.worktree,
            refs: Vec::new(),
            files: Vec::new(),
            snapshot: pending.snapshot,
            kit_undo: pending.kit_undo,
            undoes: None,
            undoable: true,
            interrupted: false,
            stale: None,
        })
    }
    fn list(
        &self,
        _worktree: &Path,
        _before: Option<&str>,
        _limit: u32,
    ) -> Result<Vec<Operation>, AppError> {
        Ok(Vec::new())
    }
    fn get(&self, _worktree: &Path, _id: &str) -> Result<Option<Operation>, AppError> {
        Ok(None)
    }
    fn recovery(&self, _worktree: &Path) -> Result<Option<crate::oplog::Recovery>, AppError> {
        Ok(None)
    }
    fn resolve_recovery(
        &self,
        _worktree: &Path,
        _choice: crate::oplog::RecoveryChoice,
    ) -> Result<Option<OperationResult>, AppError> {
        Ok(None)
    }
}

// ---- Git access (gitoxide, until the kit's state API) --------------------------------------------

fn gx(e: impl std::fmt::Display) -> AppError {
    AppError::Git {
        message: format!("Git failed: {e}"),
    }
}

/// An open repository and what names its working tree.
struct Env {
    repo: gix::Repository,
    /// The kit's repository: own refs and the state API (`tk_git::state`).
    tk: Repo,
    segment: String,
}

/// `<name>` of a linked working tree (`<workdir>/.git` is a file `gitdir: …/worktrees/<name>`).
fn linked_name(workdir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(workdir.join(".git")).ok()?;
    let dir = PathBuf::from(text.strip_prefix("gitdir:")?.trim());
    (dir.parent()?.file_name()? == "worktrees")
        .then(|| dir.file_name().map(|n| n.to_string_lossy().into_owned()))?
}

impl Env {
    fn open(worktree: &Path) -> Result<Self, AppError> {
        let tk = crate::git::open(worktree)?;
        let repo = gix::open(tk.workdir()).map_err(gx)?;
        let segment = worktree_segment(linked_name(tk.workdir()).as_deref());
        Ok(Self { repo, tk, segment })
    }

    fn repotailor_dir(&self) -> PathBuf {
        self.repo.common_dir().join("repotailor")
    }

    /// Short name of the checked-out branch; `None`: detached or unborn.
    fn branch(&self) -> Result<Option<String>, AppError> {
        Ok(self.repo.head_name().map_err(gx)?.and_then(|n| {
            n.as_bstr()
                .to_string()
                .strip_prefix("refs/heads/")
                .map(str::to_owned)
        }))
    }

    fn head(&self) -> Option<ObjectId> {
        self.repo.head_id().ok().map(|id| id.detach())
    }

    fn parked_id(&self, branch: &str) -> Result<Option<ObjectId>, AppError> {
        self.ref_id(&parked_ref(&self.segment, branch))
    }

    fn ref_id(&self, name: &str) -> Result<Option<ObjectId>, AppError> {
        match self.repo.try_find_reference(name).map_err(gx)? {
            Some(mut r) => Ok(Some(r.peel_to_id().map_err(gx)?.detach())),
            None => Ok(None),
        }
    }

    fn set_ref(&self, name: &str, id: ObjectId, must_be_new: bool) -> Result<(), AppError> {
        self.repo
            .reference(
                name,
                id,
                if must_be_new {
                    PreviousValue::MustNotExist
                } else {
                    PreviousValue::Any
                },
                "RepoTailor: parked changes",
            )
            .map_err(gx)?;
        Ok(())
    }

    /// Deletes `name` if it still is `id`.
    fn delete_ref(&self, name: &str, id: ObjectId) -> Result<(), AppError> {
        self.repo
            .edit_reference(RefEdit {
                change: Change::Delete {
                    expected: PreviousValue::MustExistAndMatch(Target::Object(id)),
                    log: RefLog::AndReference,
                },
                name: FullName::try_from(name).map_err(gx)?,
                deref: false,
            })
            .map_err(gx)?;
        Ok(())
    }

    fn tree_of(&self, commit: ObjectId) -> Result<ObjectId, AppError> {
        Ok(self
            .repo
            .find_commit(commit)
            .map_err(gx)?
            .tree_id()
            .map_err(gx)?
            .detach())
    }

    fn parents(&self, commit: ObjectId) -> Result<Vec<ObjectId>, AppError> {
        Ok(self
            .repo
            .find_commit(commit)
            .map_err(gx)?
            .parent_ids()
            .map(|p| p.detach())
            .collect())
    }

    /// Every file of a tree: path → blob and mode.
    fn flatten(
        &self,
        tree: ObjectId,
    ) -> Result<BTreeMap<String, (ObjectId, gix::object::tree::EntryMode)>, AppError> {
        fn walk(
            repo: &gix::Repository,
            tree: ObjectId,
            prefix: &str,
            out: &mut BTreeMap<String, (ObjectId, gix::object::tree::EntryMode)>,
        ) -> Result<(), AppError> {
            let tree = repo.find_tree(tree).map_err(gx)?;
            for entry in tree.iter() {
                let entry = entry.map_err(gx)?;
                let path = format!("{prefix}{}", entry.filename());
                if entry.mode().is_tree() {
                    walk(repo, entry.oid().to_owned(), &format!("{path}/"), out)?;
                } else {
                    out.insert(path, (entry.oid().to_owned(), entry.mode()));
                }
            }
            Ok(())
        }
        let mut out = BTreeMap::new();
        walk(&self.repo, tree, "", &mut out)?;
        Ok(out)
    }

    /// The index as it is in `tree` (Git's `stash apply --index`), through the kit's state API:
    /// the working files are not touched.
    fn set_index(&self, tree: ObjectId) -> Result<(), AppError> {
        let now = self
            .tk
            .capture_working_state(&tk_git::state::CaptureOptions::default())?;
        self.tk.set_state(
            &tk_git::state::StateTarget {
                refs: None,
                files: now.files.clone(),
                index: tree.to_string(),
                conflicts: None,
                merge: None,
                keep: Vec::new(),
            },
            &tk_git::state::StateExpected {
                refs: None,
                files: now.files,
            },
        )?;
        Ok(())
    }

    /// Writes a ref of the product's namespace that must not exist yet.
    fn own_new(&self, name: &str, id: ObjectId) -> Result<(), AppError> {
        Ok(self.tk.set_own_ref(name, Some(&id.to_string()), None)?)
    }

    /// Deletes a ref of the product's namespace if it still is `id`.
    fn own_delete(&self, name: &str, id: ObjectId) -> Result<(), AppError> {
        Ok(self.tk.set_own_ref(name, None, Some(&id.to_string()))?)
    }
}

// ---- the stash list, for the length of one kit `unstash` -----------------------------------------

/// `refs/stash` and its reflog as they were.
struct StashState {
    id: Option<ObjectId>,
    log: Option<String>,
}

impl Env {
    fn stash_log_path(&self) -> PathBuf {
        self.repo
            .common_dir()
            .join("logs")
            .join("refs")
            .join("stash")
    }

    fn stash_state(&self) -> Result<StashState, AppError> {
        Ok(StashState {
            id: self.ref_id("refs/stash")?,
            log: std::fs::read_to_string(self.stash_log_path()).ok(),
        })
    }

    /// Puts `id` on top of the stash list, as `git stash` does.
    fn push_stash(&self, id: ObjectId, message: &str) -> Result<(), AppError> {
        self.repo
            .edit_reference(RefEdit {
                change: Change::Update {
                    log: LogChange {
                        mode: RefLog::AndReference,
                        force_create_reflog: true,
                        message: message.into(),
                    },
                    expected: PreviousValue::Any,
                    new: Target::Object(id),
                },
                name: FullName::try_from("refs/stash").map_err(gx)?,
                deref: false,
            })
            .map_err(gx)?;
        Ok(())
    }

    fn restore_stash(&self, state: &StashState) -> Result<(), AppError> {
        let path = self.stash_log_path();
        match (&state.id, &state.log) {
            (Some(id), Some(log)) => {
                self.set_ref("refs/stash", *id, false)?;
                std::fs::write(&path, log)?;
            }
            _ => {
                if let Some(cur) = self.ref_id("refs/stash")? {
                    self.delete_ref("refs/stash", cur)?;
                }
                match std::fs::remove_file(&path) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e.into()),
                }
            }
        }
        Ok(())
    }
}

// ---- settings --------------------------------------------------------------------------------

fn settings_path(env: &Env) -> PathBuf {
    env.repotailor_dir().join(SETTINGS_FILE)
}

fn read_settings(env: &Env) -> Result<ParkingSettings, AppError> {
    let path = settings_path(env);
    if !path.is_file() {
        return Ok(ParkingSettings::default());
    }
    let file = gix::config::File::from_path_no_includes(path, gix::config::Source::Local)
        .map_err(|e| AppError::invalid(format!("cannot read .git/repotailor/config: {e}")))?;
    let enabled = file
        .boolean("parking.enabled")
        .map_err(|e| {
            AppError::invalid(format!("[parking] enabled in .git/repotailor/config: {e}"))
        })?
        .unwrap_or(true);
    Ok(ParkingSettings { enabled })
}

fn write_settings(env: &Env, settings: &ParkingSettings) -> Result<(), AppError> {
    let path = settings_path(env);
    let mut file = if path.is_file() {
        gix::config::File::from_path_no_includes(path.clone(), gix::config::Source::Local)
            .map_err(|e| AppError::invalid(format!("cannot read .git/repotailor/config: {e}")))?
    } else {
        gix::config::File::new(gix::config::file::Metadata::from(
            gix::config::Source::Local,
        ))
    };
    file.set_raw_value_by(
        "parking",
        None,
        "enabled",
        if settings.enabled { "true" } else { "false" },
    )
    .map_err(gx)?;
    std::fs::create_dir_all(env.repotailor_dir())?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, file.to_bstring())?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

// ---- what is parked ------------------------------------------------------------------------------

fn describe(env: &Env, branch: &str, commit: ObjectId) -> Result<ParkedChanges, AppError> {
    let parents = env.parents(commit)?;
    let base = *parents
        .first()
        .ok_or_else(|| AppError::invalid("the parked changes have no base commit"))?;
    let after = env.flatten(env.tree_of(commit)?)?;
    let before = env.flatten(env.tree_of(base)?)?;
    let mut files: Vec<String> = after
        .keys()
        .chain(before.keys())
        .filter(|p| after.get(*p) != before.get(*p))
        .map(|p| format!("/{p}"))
        .collect();
    if let Some(u) = parents.get(2) {
        files.extend(
            env.flatten(env.tree_of(*u)?)?
                .keys()
                .map(|p| format!("/{p}")),
        );
    }
    files.sort();
    files.dedup();
    let time = env
        .repo
        .find_commit(commit)
        .map_err(gx)?
        .time()
        .map(|t| t.seconds)
        .unwrap_or(0);
    Ok(ParkedChanges {
        branch: branch.to_owned(),
        worktree: env.segment.clone(),
        reference: parked_ref(&env.segment, branch),
        commit: commit.to_string(),
        base: base.to_string(),
        time,
        files,
        orphaned: env
            .repo
            .try_find_reference(format!("refs/heads/{branch}").as_str())
            .map_err(gx)?
            .is_none(),
    })
}

fn list_parked(env: &Env) -> Result<Vec<ParkedChanges>, AppError> {
    let prefix = format!("{PARKED_PREFIX}{}/", env.segment);
    let mut found = Vec::new();
    let refs = env.repo.references().map_err(gx)?;
    for r in refs.prefixed(prefix.as_str()).map_err(gx)? {
        let mut r = r.map_err(gx)?;
        let name = r.name().as_bstr().to_string();
        let id = r.peel_to_id().map_err(gx)?.detach();
        found.push((parked_branch(&name[prefix.len()..]), id));
    }
    let mut out = found
        .iter()
        .map(|(b, id)| describe(env, b, *id))
        .collect::<Result<Vec<_>, _>>()?;
    out.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| a.branch.cmp(&b.branch)));
    Ok(out)
}

/// The parked changes of the working tree at `worktree`, newest first. Reads only; the branch
/// switcher (wave 8) shows them as a dot (a read-only entry that needs no writer or log).
pub fn parked_in(worktree: &Path) -> Result<Vec<ParkedChanges>, AppError> {
    list_parked(&Env::open(worktree)?)
}

fn parked_for(env: &Env, branch: &str) -> Result<Option<ParkedChanges>, AppError> {
    env.parked_id(branch)?
        .map(|id| describe(env, branch, id))
        .transpose()
}

/// Files of the parked changes that would conflict when brought back onto `HEAD` (none when it
/// still is the commit they were parked on). Merges in memory; writes no ref.
fn conflicts_with_head(env: &Env, parked: &ParkedChanges) -> Result<Vec<String>, AppError> {
    let base: ObjectId = parked.base.parse().map_err(gx)?;
    let commit: ObjectId = parked.commit.parse().map_err(gx)?;
    let Some(head) = env.head() else {
        return Ok(Vec::new());
    };
    if head == base {
        return Ok(Vec::new());
    }
    let mem = env.repo.clone().with_object_memory();
    let labels = gix::merge::blob::builtin_driver::text::Labels {
        ancestor: None,
        current: None,
        other: None,
    };
    let options = mem.tree_merge_options().map_err(gx)?;
    let outcome = mem
        .merge_trees(
            env.tree_of(base)?,
            env.tree_of(head)?,
            env.tree_of(commit)?,
            labels,
            options,
        )
        .map_err(gx)?;
    if !outcome.has_unresolved_conflicts(TreatAsUnresolved::git()) {
        return Ok(Vec::new());
    }
    let mut paths: Vec<String> = outcome
        .conflicts
        .iter()
        .map(|c| format!("/{}", c.ours.location()))
        .collect();
    paths.sort();
    paths.dedup();
    Ok(paths)
}

// ---- the undo record ------------------------------------------------------------------------------

/// What an operation did that the kit's journal does not know: kept in
/// `.git/repotailor/parking/<operation id>.json` for [`GitParking::undo_operation`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parked: Option<ParkedChanges>,
    /// The index tree to set back when the parking is undone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    index_tree: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    restored: Option<ParkedChanges>,
}

fn record_path(env: &Env, id: &str) -> PathBuf {
    env.repotailor_dir()
        .join("parking")
        .join(format!("{id}.json"))
}

fn write_record(env: &Env, id: &str, record: &Record) -> Result<(), AppError> {
    let path = record_path(env, id);
    std::fs::create_dir_all(path.parent().expect("has a parent"))?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(record).map_err(gx)?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

// ---- the plan (seam) ----------------------------------------------------------------------------

/// What a switch away from the current branch would park: the changed files, or `None` when
/// parking does not apply (off, detached, unborn, a merge half done, nothing changed).
fn changes_to_park(repo: &Repo, env: &Env) -> Result<Option<Vec<String>>, AppError> {
    if !read_settings(env)?.enabled {
        return Ok(None);
    }
    let wc = repo.working_copy()?;
    if wc.detached || wc.branch.is_none() || wc.head.is_none() || wc.operation.is_some() {
        return Ok(None);
    }
    if wc
        .files
        .iter()
        .any(|f| f.state == tk_git_types::GitFileState::Conflicted)
    {
        return Ok(None);
    }
    let files: Vec<String> = wc.files.iter().map(|f| format!("/{}", f.path)).collect();
    Ok((!files.is_empty()).then_some(files))
}

/// Seam in `Writer::plan`: turns the kit's plan of a `switch` blocked by local changes into one
/// that parks them.
pub fn adjust_plan(repo: &Repo, action: &GitAction, plan: &mut GitPlan) -> Result<(), AppError> {
    let GitAction::Switch { target } = action else {
        return Ok(());
    };
    let env = Env::open(repo.workdir())?;
    let Some(current) = env.branch()? else {
        return Ok(());
    };
    if &current == target {
        return Ok(());
    }
    // Only a block by the changes themselves is lifted; any other block stays.
    if plan
        .blocked
        .as_ref()
        .is_some_and(|b| b.reason != GitBlockReason::LocalChanges)
    {
        return Ok(());
    }
    let park = changes_to_park(repo, &env)?;
    let back = parked_for(&env, target)?;
    if park.is_none() && back.is_none() {
        return Ok(());
    }
    if plan
        .blocked
        .as_ref()
        .is_some_and(|b| b.reason == GitBlockReason::LocalChanges)
        && park.is_none()
    {
        return Ok(());
    }
    plan.blocked = None;
    if let Some(files) = &park {
        if env.parked_id(&current)?.is_some() {
            plan.blocked = Some(GitBlock {
                reason: GitBlockReason::Exists,
                message: format!(
                    "There are already parked changes for {current}. Bring them back or drop them before parking more."
                ),
            });
            return Ok(());
        }
        plan.steps.insert(
            0,
            format!(
                "Parks {} on {current} and brings {} back when you return.",
                count(files.len(), "change"),
                if files.len() == 1 { "it" } else { "them" }
            ),
        );
        for f in files {
            if !plan.files.contains(f) {
                plan.files.push(f.clone());
            }
        }
        plan.refs.push(GitRefMove {
            name: parked_ref(&env.segment, &current),
            before: None,
            after: Some(String::new()),
        });
    }
    if let Some(b) = &back {
        plan.steps.push(format!(
            "Brings back the {} parked on {target}.",
            count(b.files.len(), "change")
        ));
        plan.refs.push(GitRefMove {
            name: b.reference.clone(),
            before: Some(b.commit.clone()),
            after: None,
        });
        for f in &b.files {
            if !plan.files.contains(f) {
                plan.files.push(f.clone());
            }
        }
    }
    plan.backup = true;
    plan.undoable = true;
    Ok(())
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

// ---- the operations ---------------------------------------------------------------------------------

/// What the app, the CLI and the MCP server call, on a [`Writer`] and an operation log.
pub struct GitParking<'a> {
    writer: &'a Writer<'a>,
    log: &'a dyn OperationLog,
}

impl<'a> GitParking<'a> {
    pub fn new(writer: &'a Writer<'a>, log: &'a dyn OperationLog) -> Self {
        Self { writer, log }
    }

    fn start(
        &self,
        worktree: &Path,
        action: &str,
        summary: String,
    ) -> Result<PendingOperation, AppError> {
        self.log.begin(
            worktree,
            OperationStart {
                action: action.to_owned(),
                summary,
                source: OperationSource::current(),
                actor: crate::oplog::current_actor(),
                undoes: None,
            },
        )
    }

    /// One kit action as a step of the operation.
    fn kit_step(
        &self,
        worktree: &Path,
        pending: &mut PendingOperation,
        action: &GitAction,
    ) -> Result<GitActionResult, AppError> {
        let done = self.writer.apply_unhooked(worktree, action)?;
        self.log.step(pending, done.undo.as_ref())?;
        Ok(done)
    }

    /// Parks everything that changed on `branch` and leaves the working copy at `HEAD`.
    fn park(
        &self,
        env: &Env,
        worktree: &Path,
        pending: &mut PendingOperation,
        branch: &str,
        record: &mut Record,
    ) -> Result<ParkedChanges, AppError> {
        if env.head().is_none() {
            return Err(AppError::invalid("Make the first commit first."));
        }
        let repo = crate::git::open(worktree)?;
        self.kit_step(
            worktree,
            pending,
            &GitAction::Stash {
                message: Some(format!("Parked on {branch}")),
                paths: Vec::new(),
            },
        )?;
        let top = repo
            .stashes()?
            .into_iter()
            .next()
            .ok_or_else(|| AppError::Git {
                message: "the changes were not parked".into(),
            })?;
        let commit: ObjectId = top.oid.parse().map_err(gx)?;
        let name = parked_ref(&env.segment, branch);
        env.own_new(&name, commit)?;
        let index_tree = env
            .parents(commit)?
            .get(1)
            .map(|i| env.tree_of(*i))
            .transpose()?;
        record.index_tree = index_tree.map(|t| t.to_string());
        let parked = describe(env, branch, commit)?;
        record.parked = Some(parked.clone());
        write_record(env, &pending.id, record)?;
        self.kit_step(worktree, pending, &GitAction::DropStash { index: 0 })?;
        Ok(parked)
    }

    /// Brings `parked` back onto the working copy. `Err(files)`: it would conflict, nothing
    /// was written.
    fn bring_back(
        &self,
        env: &Env,
        worktree: &Path,
        pending: &mut PendingOperation,
        parked: &ParkedChanges,
        record: &mut Record,
    ) -> Result<Result<(), Vec<String>>, AppError> {
        let conflicts = conflicts_with_head(env, parked)?;
        if !conflicts.is_empty() {
            return Ok(Err(conflicts));
        }
        let commit: ObjectId = parked.commit.parse().map_err(gx)?;
        let before = env.stash_state()?;
        env.push_stash(commit, &format!("On {}: parked", parked.branch))?;
        let action = GitAction::Unstash {
            index: 0,
            keep: false,
        };
        let mut go = || -> Result<GitActionResult, AppError> {
            let repo = crate::git::open(worktree)?;
            let plan = repo.plan(&action, false)?;
            if let Some(b) = plan.blocked {
                return Err(AppError::Git { message: b.message });
            }
            self.kit_step(worktree, pending, &action)
        };
        if let Err(e) = go() {
            env.restore_stash(&before)?;
            return Err(e);
        }
        record.restored = Some(parked.clone());
        if env
            .head()
            .is_some_and(|h| parked.base.parse().ok() == Some(h))
            && let Some(i) = env.parents(commit)?.get(1)
        {
            env.set_index(env.tree_of(*i)?)?;
        }
        env.own_delete(&parked.reference, commit)?;
        write_record(env, &pending.id, record)?;
        Ok(Ok(()))
    }

    fn finish(&self, pending: PendingOperation, summary: &str) -> Result<Operation, AppError> {
        self.log.finish(pending, summary)
    }

    /// Runs `f` as one operation: a failure is logged as `failed: …` and returned.
    fn operation<T>(
        &self,
        worktree: &Path,
        action: &str,
        summary: String,
        f: impl FnOnce(&mut PendingOperation, &mut Record) -> Result<(T, String), AppError>,
    ) -> Result<(T, Operation), AppError> {
        let env = Env::open(worktree)?;
        let mut pending = self.start(worktree, action, summary)?;
        let mut record = Record::default();
        match f(&mut pending, &mut record) {
            Ok((value, summary)) => {
                write_record(&env, &pending.id, &record)?;
                let op = self.finish(pending, &summary)?;
                Ok((value, op))
            }
            Err(e) => {
                let _ = write_record(&env, &pending.id, &record);
                let _ = self.finish(pending, &format!("failed: {e}"));
                Err(e)
            }
        }
    }

    /// Takes an operation of this module back: the kit's steps in reverse, the parked refs and
    /// the index as they were (invariant 2). Refuses, changing nothing more, when a step is stale.
    pub fn undo_operation(&self, worktree: &Path, operation: &Operation) -> Result<(), AppError> {
        let env = Env::open(worktree)?;
        let record: Record = match std::fs::read(record_path(&env, &operation.id)) {
            Ok(b) => serde_json::from_slice(&b).map_err(gx)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Record::default(),
            Err(e) => return Err(e.into()),
        };
        let mut ids = operation.kit_undo.iter().rev();
        if let Some(back) = &record.restored {
            if let Some(id) = ids.next() {
                self.writer.undo(worktree, id)?;
            }
            // The parked commit is on top of the stash list again: take it off.
            self.writer
                .apply_unhooked(worktree, &GitAction::DropStash { index: 0 })?;
            let commit: ObjectId = back.commit.parse().map_err(gx)?;
            if env.ref_id(&back.reference)?.is_none() {
                env.own_new(&back.reference, commit)?;
            }
        }
        for id in ids {
            self.writer.undo(worktree, id)?;
        }
        if let Some(parked) = &record.parked {
            let commit: ObjectId = parked.commit.parse().map_err(gx)?;
            if env.ref_id(&parked.reference)? == Some(commit) {
                env.own_delete(&parked.reference, commit)?;
            }
            if let Some(tree) = &record.index_tree {
                env.set_index(tree.parse().map_err(gx)?)?;
            }
        }
        Ok(())
    }

    fn switch_inner(&self, worktree: &Path, target: &str) -> Result<SwitchOutcome, AppError> {
        let env = Env::open(worktree)?;
        let repo = crate::git::open(worktree)?;
        let current = env.branch()?;
        let park_files = match &current {
            Some(c) if c != target => changes_to_park(&repo, &env)?,
            _ => None,
        };
        let mut summary = format!("Switched to {target}");
        if let Some(files) = &park_files {
            summary = format!(
                "Parked {} and switched to {target}",
                count(files.len(), "change")
            );
        }
        let mut parked = None;
        let mut restored = None;
        let mut conflicts = Vec::new();
        let ((), operation) = self.operation(worktree, "switch-parked", summary.clone(), |pending, record| {
            if let (Some(_), Some(branch)) = (&park_files, &current) {
                if env.parked_id(branch)?.is_some() {
                    return Err(AppError::Git {
                        message: format!("There are already parked changes for {branch}. Bring them back or drop them before parking more."),
                    });
                }
                parked = Some(self.park(&env, worktree, pending, branch, record)?);
            }
            self.kit_step(
                worktree,
                pending,
                &GitAction::Switch {
                    target: target.to_owned(),
                },
            )?;
            let env = Env::open(worktree)?;
            let now_on = env.branch()?;
            let mut text = summary.clone();
            if let Some(branch) = now_on
                && let Some(back) = parked_for(&env, &branch)?
            {
                match self.bring_back(&env, worktree, pending, &back, record)? {
                    Ok(()) => {
                        text = format!("{text}, brought back {}", count(back.files.len(), "change"));
                        restored = Some(back);
                    }
                    Err(files) => {
                        text = format!("{text}; the changes parked on {branch} conflict with it and stay parked ({})", files.join(", "));
                        conflicts = files;
                    }
                }
            }
            Ok(((), text))
        })?;
        Ok(SwitchOutcome {
            result: OperationResult {
                message: operation.summary.clone(),
                operation,
                reload: true,
                outcome: None,
            },
            parked,
            restored,
            conflicts,
        })
    }
}

impl ParkingService for GitParking<'_> {
    fn parked(&self, worktree: &Path) -> Result<Vec<ParkedChanges>, AppError> {
        list_parked(&Env::open(worktree)?)
    }

    fn switch(&self, worktree: &Path, target: &str) -> Result<SwitchOutcome, AppError> {
        // The kit refuses what cannot run (unknown target, a merge half done) before anything
        // is parked; this plan includes the parking seam.
        let plan = self.writer.plan(
            worktree,
            &GitAction::Switch {
                target: target.to_owned(),
            },
        )?;
        if let Some(b) = plan.blocked {
            return Err(AppError::Git { message: b.message });
        }
        self.switch_inner(worktree, target)
    }

    fn unpark(&self, worktree: &Path, branch: &str) -> Result<OperationResult, AppError> {
        let env = Env::open(worktree)?;
        let parked = parked_for(&env, branch)?
            .ok_or_else(|| AppError::not_found(format!("nothing is parked for {branch}")))?;
        let mut conflicts = Vec::new();
        let ((), operation) = self.operation(
            worktree,
            "unpark",
            format!("Brought back the changes parked on {branch}"),
            |pending, record| match self.bring_back(&env, worktree, pending, &parked, record)? {
                Ok(()) => Ok((
                    (),
                    format!(
                        "Brought back {} parked on {branch}",
                        count(parked.files.len(), "change")
                    ),
                )),
                Err(files) => {
                    conflicts = files;
                    Ok(((), format!("Nothing brought back from {branch}")))
                }
            },
        )?;
        if !conflicts.is_empty() {
            return Err(AppError::Git {
                message: format!(
                    "The changes parked on {branch} conflict with this commit in {}. They stay parked; switch to {branch} to bring them back there.",
                    conflicts.join(", ")
                ),
            });
        }
        Ok(OperationResult {
            message: operation.summary.clone(),
            operation,
            reload: true,
            outcome: None,
        })
    }

    fn drop_parked(&self, worktree: &Path, branch: &str) -> Result<Vec<ParkedChanges>, AppError> {
        let env = Env::open(worktree)?;
        let parked = parked_for(&env, branch)?
            .ok_or_else(|| AppError::not_found(format!("nothing is parked for {branch}")))?;
        let commit: ObjectId = parked.commit.parse().map_err(gx)?;
        // The snapshot of `begin` keeps the working files; a backup ref keeps the parked commit,
        // so `git stash apply <backup>` still brings it back.
        self.operation(
            worktree,
            "drop-parked",
            format!("Dropped the changes parked on {branch}"),
            |_, _| {
                let at = now();
                let mut n = 1;
                loop {
                    let name = if n == 1 {
                        format!(
                            "refs/repotailor/backup/{at}/parked-{}",
                            crate::oplog::parked_ref("", branch)
                                .trim_start_matches(PARKED_PREFIX)
                                .trim_start_matches('/')
                        )
                    } else {
                        format!(
                            "refs/repotailor/backup/{at}/parked-{}-{n}",
                            crate::oplog::parked_ref("", branch)
                                .trim_start_matches(PARKED_PREFIX)
                                .trim_start_matches('/')
                        )
                    };
                    if env.ref_id(&name)?.is_none() {
                        env.own_new(&name, commit)?;
                        break;
                    }
                    n += 1;
                }
                env.own_delete(&parked.reference, commit)?;
                Ok((
                    (),
                    format!(
                        "Dropped {} parked on {branch}",
                        count(parked.files.len(), "change")
                    ),
                ))
            },
        )?;
        list_parked(&env)
    }

    fn settings(&self, worktree: &Path) -> Result<ParkingSettings, AppError> {
        read_settings(&Env::open(worktree)?)
    }

    fn set_settings(
        &self,
        worktree: &Path,
        settings: &ParkingSettings,
    ) -> Result<ParkingSettings, AppError> {
        let env = Env::open(worktree)?;
        write_settings(&env, settings)?;
        read_settings(&env)
    }
}

/// Seam in `Writer::apply`: runs a `switch` with parking and answers `Some`, or `None` to let
/// the writer run the action itself (nothing to park or bring back).
pub fn intercept(
    writer: &Writer<'_>,
    worktree: &Path,
    action: &GitAction,
) -> Result<Option<GitActionResult>, AppError> {
    let GitAction::Switch { target } = action else {
        return Ok(None);
    };
    let env = Env::open(worktree)?;
    let repo = crate::git::open(worktree)?;
    let Some(current) = env.branch()? else {
        return Ok(None);
    };
    if &current == target {
        return Ok(None);
    }
    let park = changes_to_park(&repo, &env)?;
    let back = parked_for(&env, target)?;
    if park.is_none() && back.is_none() {
        return Ok(None);
    }
    let log = operation_log();
    let service = GitParking::new(writer, log.as_ref());
    let outcome = service.switch(worktree, target)?;
    Ok(Some(GitActionResult {
        message: outcome.result.message,
        undo: None,
        outcome: None,
        reload: true,
    }))
}

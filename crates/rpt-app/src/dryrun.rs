// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Dry runs (wave 2, strand C): run an action in memory, show the resulting graph and diff,
//! then accept or discard it.
//!
//! A dry run computes the action's objects in an in-memory object store (the kit's
//! `Repo::dry_run`, gix object memory): nothing in `.git` and nothing in the working tree
//! changes, also not after discarding. Accepting writes exactly those objects and moves the refs
//! to the previewed ids (backup ref, journal entry, operation log), so the result is the
//! preview byte for byte; when the repository moved since, accepting is refused and a new dry
//! run is offered. At most 8 dry runs per repository are kept in memory, dropped after 10
//! minutes or when another tab becomes active. The time machine's restore preview and the
//! secret rescue preview use the same type.
//!
//! Dry runs exist for the actions that make or replace commits or move or delete a branch
//! (`tk_git::dry_run_supported`): merge, pull (it merges what was fetched last and downloads
//! nothing, also when accepted), cherry-pick, revert, reset, amend, rewrite, delete-branch and
//! commit. `DryRun.files` are the working files from now to the result when they move, else the
//! files of the branch's new commit against its old one (commit, amend, a reset that keeps the
//! files).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
/// The kit repository [`WriteRepos::open`] answers with.
pub use tk_git::Repo;
use tk_git::{ActionOptions, DryRunOutcome, NoCredentials};
use tk_git_types::actions::{GitAction, GitBlock, GitPlan, GitRefMove};
use tk_git_types::graph::{GitChangedFile, GitGraphPage};
use tk_git_types::{GitDiff, GitIdentity};

use crate::AppError;
use crate::oplog::{OperationLog, OperationResult, OperationSource, OperationStart};
use crate::sync::Writer;

/// The preview of an action, a restore or a rescue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DryRun {
    /// Handle for `accept`, `discard` and `file_diff`; empty for previews that are not kept
    /// (restore, rescue: they are applied by their own command).
    pub id: String,
    /// What it would do, plain words.
    pub summary: String,
    /// The kit's plan when the preview is of a `GitAction`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<GitPlan>,
    /// Ref moves with the real ids of the result.
    pub refs: Vec<GitRefMove>,
    /// The graph as it would be: the commits around the moved refs, refs as afterwards (the
    /// kit's graph view draws it).
    pub graph: GitGraphPage,
    /// Commits no ref reaches afterwards (the backup ref keeps them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_behind: Vec<String>,
    /// Working files from now to the result (see the module docs).
    pub files: Vec<GitChangedFile>,
    /// Files that would conflict (repository-relative, leading `/`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// Why it cannot be accepted now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked: Option<GitBlock>,
    /// Accepting reproduces the preview exactly (same commit ids); `false` when the action has
    /// to run again (a merge with conflicts, a network action).
    pub exact: bool,
}

/// What the app, the CLI and the MCP server call (strand C).
pub trait DryRunService: Send + Sync {
    fn run(&self, worktree: &Path, action: &GitAction) -> Result<DryRun, AppError>;
    /// The diff of one file of the preview (from the working file to the result).
    fn file_diff(&self, worktree: &Path, id: &str, path: &str) -> Result<GitDiff, AppError>;
    fn accept(&self, worktree: &Path, id: &str) -> Result<OperationResult, AppError>;
    /// Forgets the dry run (memory only).
    fn discard(&self, worktree: &Path, id: &str) -> Result<(), AppError>;
}

/// Dry runs kept at most per repository; a new one drops the oldest.
pub const MAX_DRY_RUNS: usize = 8;
/// A dry run is forgotten after this long.
pub const MAX_AGE: Duration = Duration::from_secs(10 * 60);
/// The operation-log tag of an accepted dry run.
pub const ACCEPT_ACTION: &str = "accept-dry-run";

struct Kept {
    id: String,
    created: Instant,
    outcome: DryRunOutcome,
}

/// The dry runs of every repository, in memory only (one per app; the desktop app manages it).
pub struct DryRuns {
    kept: Mutex<HashMap<PathBuf, Vec<Kept>>>,
    seq: AtomicU64,
    max_age: Duration,
}

impl Default for DryRuns {
    fn default() -> Self {
        Self::new()
    }
}

impl DryRuns {
    pub fn new() -> Self {
        Self::with_max_age(MAX_AGE)
    }

    /// With another lifetime than [`MAX_AGE`] (tests).
    pub fn with_max_age(max_age: Duration) -> Self {
        Self {
            kept: Mutex::new(HashMap::new()),
            seq: AtomicU64::new(1),
            max_age,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, Vec<Kept>>> {
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        for list in kept.values_mut() {
            list.retain(|k| now.duration_since(k.created) < self.max_age);
        }
        kept.retain(|_, list| !list.is_empty());
        kept
    }

    /// Ids of the dry runs kept for `worktree`, oldest first.
    pub fn ids(&self, worktree: &Path) -> Vec<String> {
        self.lock()
            .get(worktree)
            .map(|l| l.iter().map(|k| k.id.clone()).collect())
            .unwrap_or_default()
    }

    /// How many dry runs are kept in all.
    pub fn len(&self) -> usize {
        self.lock().values().map(Vec::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Another tab became active: every dry run of another repository is dropped.
    pub fn keep_only(&self, active: Option<&Path>) {
        self.lock().retain(|path, _| Some(path.as_path()) == active);
    }

    fn insert(&self, worktree: &Path, outcome: DryRunOutcome) -> String {
        let id = format!("dry-{}", self.seq.fetch_add(1, Ordering::Relaxed));
        let mut kept = self.lock();
        let list = kept.entry(worktree.to_path_buf()).or_default();
        while list.len() >= MAX_DRY_RUNS {
            list.remove(0);
        }
        list.push(Kept {
            id: id.clone(),
            created: Instant::now(),
            outcome,
        });
        id
    }

    fn take(&self, worktree: &Path, id: &str) -> Result<Kept, AppError> {
        let mut kept = self.lock();
        let list = kept.get_mut(worktree).ok_or_else(|| gone(id))?;
        let at = list
            .iter()
            .position(|k| k.id == id)
            .ok_or_else(|| gone(id))?;
        Ok(list.remove(at))
    }

    fn put_back(&self, worktree: &Path, k: Kept) {
        let mut kept = self.lock();
        let list = kept.entry(worktree.to_path_buf()).or_default();
        list.push(k);
        list.sort_by_key(|k| k.created);
    }

    fn with<T>(
        &self,
        worktree: &Path,
        id: &str,
        f: impl FnOnce(&DryRunOutcome) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let kept = self.lock();
        let k = kept
            .get(worktree)
            .and_then(|l| l.iter().find(|k| k.id == id))
            .ok_or_else(|| gone(id))?;
        f(&k.outcome)
    }
}

fn gone(id: &str) -> AppError {
    AppError::not_found(format!(
        "The dry run {id} is no longer there (dry runs are kept for 10 minutes). Try it again."
    ))
}

/// The wire form of a kit dry run.
fn wire(id: String, o: &DryRunOutcome) -> DryRun {
    DryRun {
        id,
        summary: o.summary.clone(),
        plan: Some(o.plan.clone()),
        refs: o.refs.clone(),
        graph: o.graph.clone(),
        left_behind: o.left_behind.clone(),
        files: o.files.clone(),
        conflicts: o.conflicts.clone(),
        warnings: o.warnings.clone(),
        blocked: o.plan.blocked.clone(),
        exact: o.exact,
    }
}

/// How a dry run opens a repository: as a write would (`sync::Writer::open`: secret scanner,
/// the profile's identity, signing), so the previewed commits are the ones accepting writes.
pub trait WriteRepos: Send + Sync {
    fn open(&self, worktree: &Path) -> Result<Repo, AppError>;
    /// The identity the user gave the app (commits when neither a profile nor the Git
    /// configuration has one).
    fn identity(&self) -> Option<GitIdentity>;
    /// A commit was written in `worktree` (the profile's "this once" choice ends).
    fn committed(&self, _worktree: &Path) {}
}

/// [`WriteRepos`] without profiles and signing (the CLI before wave 4, tests).
#[derive(Debug, Clone, Default)]
pub struct PlainRepos {
    pub identity: Option<GitIdentity>,
}

impl WriteRepos for PlainRepos {
    fn open(&self, worktree: &Path) -> Result<Repo, AppError> {
        Writer {
            profiles: None,
            committed: None,
            signer: None,
            credentials: &NoCredentials,
            identity: self.identity.clone(),
            unsaved: false,
        }
        .open(worktree)
    }
    fn identity(&self) -> Option<GitIdentity> {
        self.identity.clone()
    }
}

/// [`DryRunService`] on the kit: dry runs kept in `runs`, repositories opened for writing by
/// `repos`, accepting recorded in `log`.
pub struct GitDryRun<'a> {
    pub runs: &'a DryRuns,
    pub repos: &'a dyn WriteRepos,
    pub log: &'a dyn OperationLog,
}

impl DryRunService for GitDryRun<'_> {
    fn run(&self, worktree: &Path, action: &GitAction) -> Result<DryRun, AppError> {
        if !tk_git::dry_run_supported(action) {
            return Err(AppError::unsupported(format!(
                "There is no dry run for {}: its plan says what it does.",
                action_name(action)
            )));
        }
        let repo = self.repos.open(worktree)?;
        let identity = self.repos.identity();
        let outcome = repo.dry_run(action, &options(identity.as_ref()))?;
        let mut dry = wire(String::new(), &outcome);
        // A blocked plan is shown, not kept: there is nothing to accept.
        if outcome.plan.blocked.is_none() {
            dry.id = self.runs.insert(worktree, outcome);
        }
        Ok(dry)
    }

    fn file_diff(&self, worktree: &Path, id: &str, path: &str) -> Result<GitDiff, AppError> {
        let repo = crate::git::open(worktree)?;
        self.runs
            .with(worktree, id, |o| Ok(repo.dry_run_file_diff(o, path)?))
    }

    fn accept(&self, worktree: &Path, id: &str) -> Result<OperationResult, AppError> {
        let kept = self.runs.take(worktree, id)?;
        let repo = match self.repos.open(worktree) {
            Ok(r) => r,
            Err(e) => {
                self.runs.put_back(worktree, kept);
                return Err(e);
            }
        };
        // Refused before anything is logged or changed: the repository moved since (the dry
        // run is dropped; the view offers a new one).
        if let Some(stale) = repo.dry_run_stale(&kept.outcome)? {
            return Err(AppError::Git { message: stale });
        }
        let mut pending = self.log.begin(
            worktree,
            OperationStart {
                action: ACCEPT_ACTION.into(),
                summary: format!("Dry run accepted: {}", kept.outcome.summary),
                source: OperationSource::current(),
                actor: crate::oplog::current_actor(),
                undoes: None,
            },
        )?;
        crate::oplog::crash_point("accept-dry-run");
        let identity = self.repos.identity();
        match repo.accept_dry_run(&kept.outcome, &options(identity.as_ref())) {
            Ok(done) => {
                if matches!(
                    kept.outcome.plan.action,
                    GitAction::Commit { .. } | GitAction::Amend { .. }
                ) {
                    self.repos.committed(worktree);
                }
                self.log.step(&mut pending, done.undo.as_ref())?;
                let operation = self.log.finish(pending, &done.message)?;
                Ok(OperationResult {
                    message: done.message,
                    operation,
                    reload: done.reload,
                    outcome: done.outcome,
                })
            }
            Err(e) => {
                let e = AppError::from(e);
                let _ = self.log.finish(pending, &format!("failed: {e}"));
                Err(e)
            }
        }
    }

    fn discard(&self, worktree: &Path, id: &str) -> Result<(), AppError> {
        // Discarding what is gone already is fine: the result is the same.
        let _ = self.runs.take(worktree, id);
        Ok(())
    }
}

fn options(identity: Option<&GitIdentity>) -> ActionOptions<'_> {
    ActionOptions {
        // RepoTailor has no unsaved edits of its own.
        unsaved: false,
        // Nothing a dry run accepts goes to the network (a pull merges what was fetched).
        credentials: &NoCredentials,
        identity,
    }
}

/// The action's tag for messages (`merge`, `push` …).
fn action_name(action: &GitAction) -> String {
    serde_json::to_value(action)
        .ok()
        .and_then(|v| v.get("action").and_then(|a| a.as_str()).map(str::to_owned))
        .unwrap_or_else(|| "this action".into())
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Repository maintenance (wave 4, strand B; interface): tidy up merged, orphaned and old
//! branches, find large files in the history, check the repository's health.
//!
//! The rules (docs/wellen/welle-4.md, decision 10):
//! - Everything stays local. Cleaning up deletes local branches only, as **one** operation
//!   ([`ACTION_CLEANUP`], snapshot before it, undo restores every branch at its tip); it has a
//!   dry run. Protected branches (wave 3 B and `.repotailor.yml`), branches checked out in any
//!   worktree and the current branch are never candidates ([`KeptBranch`]).
//! - Large files and health only read. Their fixes are existing actions ([`HealthFix`]); there
//!   is no `git gc`, no repack and no history rewrite.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::AppError;
use crate::dryrun::DryRun;
use crate::oplog::OperationResult;
use crate::sync::Writer;

/// The operation-log tag of a cleanup.
pub const ACTION_CLEANUP: &str = "cleanup-branches";
/// A branch whose tip is older than this many days is "old" unless the request says otherwise.
pub const DEFAULT_STALE_DAYS: u32 = 90;
/// Blobs from this size on are "large" unless the query says otherwise (5 MiB).
pub const DEFAULT_LARGE_BYTES: u64 = 5 * 1024 * 1024;
/// At most this many large blobs are listed unless the query says otherwise.
pub const DEFAULT_LARGE_LIMIT: u32 = 50;
/// The health checks, by [`HealthFinding::id`] (each has a fixture that triggers it, B-4).
pub const HEALTH_CHECKS: &[&str] = &[
    "connectivity",
    "operation-in-progress",
    "detached-head",
    "no-upstream",
    "loose-objects",
    "shallow",
    "lfs-missing",
    "submodules-uninitialized",
    "snapshots-size",
    "hooks-shell",
];

/// Why a branch is offered for cleanup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "kebab-case")]
pub enum BranchReason {
    /// Every commit is in `into` (`git branch --merged <into>`).
    Merged { into: String },
    /// Its upstream no longer exists (`: gone]` in `git branch -vv`).
    Gone { upstream: String },
    /// The tip is older than the threshold.
    Stale { days: u32 },
}

/// A local branch that may go.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchCandidate {
    /// Short name (`feature/login`).
    pub name: String,
    pub tip: String,
    /// Commit time of the tip, Unix seconds.
    pub time: i64,
    pub reasons: Vec<BranchReason>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    /// Commits on no other branch (deleting it leaves them to the backup ref only).
    pub unique_commits: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeptReason {
    Protected,
    Current,
    /// Checked out in another worktree.
    CheckedOut,
}

/// A branch that would qualify but is never offered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptBranch {
    pub name: String,
    pub why: KeptReason,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BranchReport {
    /// What "merged" is measured against (`origin/HEAD`, else `main`/`master`); `None`: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
    pub candidates: Vec<BranchCandidate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<KeptBranch>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LargeFileQuery {
    /// Default [`DEFAULT_LARGE_BYTES`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_bytes: Option<u64>,
    /// Default [`DEFAULT_LARGE_LIMIT`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// A large blob reachable from a ref outside `refs/repotailor/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LargeBlob {
    pub oid: String,
    /// Repository-relative, leading `/` (the path it was first added under).
    pub path: String,
    pub size: u64,
    /// The commit that added it first, and its time.
    pub commit: String,
    pub time: i64,
    /// Still in the tree of `HEAD`.
    pub in_head: bool,
    /// The path is routed through LFS now (`filter=lfs`).
    pub lfs: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LargeFiles {
    /// Largest first.
    pub blobs: Vec<LargeBlob>,
    pub scanned_commits: u32,
    /// More blobs qualify than `limit`.
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HealthSeverity {
    Info,
    Warning,
    Problem,
}

/// The way out of a finding: an action the app already has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "fix", rename_all = "kebab-case")]
pub enum HealthFix {
    /// Time machine retention now (`timemachine::prune`).
    PruneSnapshots,
    /// `lfs_pull` of the missing objects.
    DownloadLfs,
    /// `submodules_update` with `init`.
    InitSubmodules,
    /// Publish the branch (sets its upstream).
    SetUpstream { branch: String },
    /// Continue or abort the merge, rebase, cherry-pick or revert in progress.
    FinishOperation,
    /// Switch to a branch.
    SwitchBranch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthFinding {
    /// One of [`HEALTH_CHECKS`].
    pub id: String,
    pub severity: HealthSeverity,
    pub title: String,
    /// Plain words: what it means and why it matters.
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<HealthFix>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ObjectStats {
    pub loose: u64,
    pub packs: u32,
    /// Size of `.git/objects` on disk.
    pub bytes: u64,
}

/// What RepoTailor keeps of its own in this repository (`refs/repotailor/`, `.git/repotailor/`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct OwnStats {
    pub snapshots: u32,
    pub operations: u32,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct HealthReport {
    /// Only checks that found something; an empty list is a healthy repository.
    pub findings: Vec<HealthFinding>,
    pub objects: ObjectStats,
    pub own: OwnStats,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CleanupRequest {
    /// Short names of local branches; each must be a candidate.
    pub branches: Vec<String>,
}

/// What the app, the CLI and the MCP server call (strand B).
pub trait MaintenanceService: Send + Sync {
    /// `stale_days`: default [`DEFAULT_STALE_DAYS`].
    fn branches(&self, worktree: &Path, stale_days: Option<u32>) -> Result<BranchReport, AppError>;
    fn large_files(&self, worktree: &Path, query: &LargeFileQuery) -> Result<LargeFiles, AppError>;
    fn health(&self, worktree: &Path) -> Result<HealthReport, AppError>;
    fn cleanup_plan(&self, worktree: &Path, request: &CleanupRequest) -> Result<DryRun, AppError>;
    fn cleanup(
        &self,
        worktree: &Path,
        request: &CleanupRequest,
    ) -> Result<OperationResult, AppError>;
}

mod branches;
mod cleanup;
mod health;
mod large;

pub use health::Limits as HealthLimits;

fn gx(e: impl std::fmt::Display) -> AppError {
    AppError::Git {
        message: format!("Git failed: {e}"),
    }
}

/// The report of the branches at time `now` (Unix seconds); [`MaintenanceService::branches`]
/// with a clock, for tests.
pub fn branches_at(
    worktree: &Path,
    stale_days: Option<u32>,
    now: i64,
) -> Result<BranchReport, AppError> {
    branches::report(worktree, stale_days, now)
}

/// [`MaintenanceService::health`] with other limits (tests).
pub fn health_with(worktree: &Path, limits: &HealthLimits) -> Result<HealthReport, AppError> {
    health::report(worktree, limits, &health::real_hooks_problem)
}

/// [`health_with`] on another machine: `hooks_problem` says which hooks cannot run there
/// (tests).
pub fn health_on(
    worktree: &Path,
    limits: &HealthLimits,
    hooks_problem: &dyn Fn(&Path) -> Option<String>,
) -> Result<HealthReport, AppError> {
    health::report(worktree, limits, hooks_problem)
}

/// Strand B's service on the kit, the operation log and a [`Writer`] (profile, hooks and team
/// rules apply to the deletions as to every other write).
pub struct GitMaintenance<'a, 'w> {
    pub writer: &'a Writer<'w>,
}

impl GitMaintenance<'_, '_> {
    // Not `MaintenanceService`: the writer is not `Sync`. The methods are the same.

    pub fn branches(
        &self,
        worktree: &Path,
        stale_days: Option<u32>,
    ) -> Result<BranchReport, AppError> {
        branches_at(worktree, stale_days, crate::timemachine::unix_now())
    }

    pub fn large_files(
        &self,
        worktree: &Path,
        query: &LargeFileQuery,
    ) -> Result<LargeFiles, AppError> {
        large::find(worktree, query)
    }

    pub fn health(&self, worktree: &Path) -> Result<HealthReport, AppError> {
        health_with(worktree, &HealthLimits::default())
    }

    pub fn cleanup_plan(
        &self,
        worktree: &Path,
        request: &CleanupRequest,
    ) -> Result<DryRun, AppError> {
        cleanup::plan(worktree, request)
    }

    pub fn cleanup(
        &self,
        worktree: &Path,
        request: &CleanupRequest,
    ) -> Result<OperationResult, AppError> {
        cleanup::run(self.writer, worktree, request)
    }
}

/// The service without a shell around it (the CLI, tests): no profile, no signing and no
/// credentials, which deleting local branches does not need. The app uses [`GitMaintenance`]
/// with its writer.
#[derive(Debug, Clone, Copy, Default)]
pub struct Maintenance;

impl MaintenanceService for Maintenance {
    fn branches(&self, worktree: &Path, stale_days: Option<u32>) -> Result<BranchReport, AppError> {
        branches_at(worktree, stale_days, crate::timemachine::unix_now())
    }

    fn large_files(&self, worktree: &Path, query: &LargeFileQuery) -> Result<LargeFiles, AppError> {
        large::find(worktree, query)
    }

    fn health(&self, worktree: &Path) -> Result<HealthReport, AppError> {
        health_with(worktree, &HealthLimits::default())
    }

    fn cleanup_plan(&self, worktree: &Path, request: &CleanupRequest) -> Result<DryRun, AppError> {
        cleanup::plan(worktree, request)
    }

    fn cleanup(
        &self,
        worktree: &Path,
        request: &CleanupRequest,
    ) -> Result<OperationResult, AppError> {
        let writer = Writer {
            profiles: None,
            committed: None,
            signer: None,
            credentials: &tk_git::NoCredentials,
            identity: None,
            unsaved: false,
        };
        cleanup::run(&writer, worktree, request)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn health_checks_are_unique_kebab_ids() {
        let mut seen = std::collections::HashSet::new();
        for id in super::HEALTH_CHECKS {
            assert!(seen.insert(*id), "{id} twice");
            assert!(
                id.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
                "{id}"
            );
        }
        assert_eq!(super::DEFAULT_LARGE_BYTES, 5_242_880);
    }
}

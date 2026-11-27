// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Secret protection (wave 2, strand F; interface only): the scan before a push and the rescue
//! wizard for secrets already committed. The scan before every commit is wave 1's
//! (`crate::sync::SecretScanner`).
//!
//! - Before a push, every file the outgoing commits (those on no remote-tracking ref) add or
//!   change is scanned with the same scanner and markers as a commit; a finding stops the push
//!   with commit, path and line, the value masked.
//! - The rescue replaces the secret in the whole local, unpublished history (the kit's
//!   `rewrite_blobs`: untouched objects keep their ids), with backup refs, a dry run first
//!   ([`crate::dryrun::DryRun`]) and an undo. A branch whose affected commits are on a remote
//!   is refused with advice: revoke the secret (pushing rewritten history needs
//!   force-with-lease, wave 3).
//! - The secret itself never crosses this boundary and never reaches a log, an error message
//!   or the operation log (product principle 4).

use std::path::Path;

use serde::{Deserialize, Serialize};
use tk_git::Repo;
use tk_git_types::GitCommit;
use tk_git_types::actions::GitAction;

use crate::AppError;
use crate::dryrun::DryRun;
use crate::oplog::OperationResult;

/// A finding of the scanner in a commit (the kit's `SecretFinding` plus the commit).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitFinding {
    pub commit: String,
    #[serde(flatten)]
    pub finding: tk_scan::Finding,
}

/// What a push would send, scanned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutgoingScan {
    /// The branch that would be pushed (short name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Where it would go (`refs/remotes/origin/x`); `None`: not published yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    /// The outgoing commits, newest first.
    pub commits: Vec<GitCommit>,
    pub findings: Vec<CommitFinding>,
}

/// Which secrets to remove from the history: findings as `scan_history` or `scan_outgoing`
/// reported them (the core finds the value again; it never comes from the UI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RescueRequest {
    pub findings: Vec<CommitFinding>,
    /// What replaces the value in every file of the history.
    pub replacement: String,
}

/// What the app, the CLI and the MCP server call (strand F).
pub trait SecretProtectionService: Send + Sync {
    fn scan_outgoing(&self, worktree: &Path) -> Result<OutgoingScan, AppError>;
    /// Every finding in the local history (branches and `HEAD`, not backups or tags).
    fn scan_history(&self, worktree: &Path) -> Result<Vec<CommitFinding>, AppError>;
    fn rescue_plan(&self, worktree: &Path, request: &RescueRequest) -> Result<DryRun, AppError>;
    fn rescue(&self, worktree: &Path, request: &RescueRequest)
    -> Result<OperationResult, AppError>;
}

/// Seam in `Writer::push`: refuses a push (`push` or `publish`) whose outgoing commits contain a
/// secret (strand F). Until then: lets every push through, as in wave 1.
pub fn check_push(_repo: &Repo, _worktree: &Path, _action: &GitAction) -> Result<(), AppError> {
    Ok(())
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Force push with lease and protected branches (wave 3, strand B; interface).
//!
//! - A force push is always `--force-with-lease=<ref>:<expect>` plus `--force-if-includes`:
//!   `expect` is the remote tip the user saw in the plan ([`ForcePushPlan::expect`]), not
//!   whatever the background fetch moved the tracking ref to since. There is no force push
//!   without a lease. The kit's `GitAction::ForcePush` (tailor-kit `w3/force-push`) runs it with
//!   `Repo::with_force_push(true)`; a backup ref keeps the overwritten remote tip, undo sets it
//!   back with a lease against the pushed value.
//! - Protected branches ([`ProtectedBranches`]) live in `.git/gittailor/config`:
//!   `[protected] branch = <pattern>` (several; they replace the default), `[protected] none =
//!   true` (nothing protected). A force push there, and a rebase of their published commits, is
//!   refused (`GitBlockReason::Protected`). The kit gets the patterns with `Repo::with_protected`.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tk_git_types::GitCommit;
use tk_git_types::actions::GitPlan;

use crate::AppError;
use crate::oplog::OperationResult;

/// Protected when nothing else is configured (Technische Leitplanken).
pub const DEFAULT_PROTECTED: &[&str] = &["main", "master", "release/*"];
/// `git config -f .git/gittailor/config --get-all protected.branch`.
pub const CONFIG_BRANCH: &str = "protected.branch";
/// `protected.none = true`: no branch is protected.
pub const CONFIG_NONE: &str = "protected.none";
/// The operation-log tag (the kit's action tag).
pub const ACTION: &str = "force-push";

/// Where the patterns came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProtectedSource {
    /// [`DEFAULT_PROTECTED`].
    Default,
    /// `.git/gittailor/config`.
    Repository,
}

/// The protected branches of a repository. `*` matches any characters but `/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectedBranches {
    pub patterns: Vec<String>,
    pub source: ProtectedSource,
}

impl ProtectedBranches {
    /// The default set.
    pub fn default_set() -> Self {
        Self {
            patterns: DEFAULT_PROTECTED.iter().map(|p| (*p).to_owned()).collect(),
            source: ProtectedSource::Default,
        }
    }

    /// Whether `branch` (short name) matches one of the patterns.
    pub fn matches(&self, branch: &str) -> bool {
        self.patterns.iter().any(|p| glob(p, branch))
    }
}

/// `*` stands for any run of characters without `/`; everything else is literal.
fn glob(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == name,
        Some((head, tail)) => {
            let Some(rest) = name.strip_prefix(head) else {
                return false;
            };
            (0..=rest.len())
                .take_while(|&i| !rest[..i].contains('/'))
                .filter(|&i| rest.is_char_boundary(i))
                .any(|i| glob(tail, &rest[i..]))
        }
    }
}

/// A force push as the app asks for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForcePushRequest {
    /// `None`: the current branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The remote tip the user saw in the plan (full id).
    pub expect: String,
}

/// What a force push would do (reads only; no network beyond what the last fetch brought).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForcePushPlan {
    pub branch: String,
    pub remote: String,
    /// `refs/heads/<branch>` on the remote.
    pub remote_ref: String,
    /// The remote tip as last fetched: the lease, to send back in [`ForcePushRequest::expect`].
    pub expect: String,
    /// The local tip that is sent.
    pub local: String,
    /// Commits on the remote that the push takes away (the backup ref keeps them).
    pub overwritten: Vec<GitCommit>,
    /// The remote tip was integrated locally (`--force-if-includes`); `false` blocks.
    pub integrated: bool,
    /// The kit's plan (steps, refs, warnings, blocked: `protected`, `rejected`).
    pub plan: GitPlan,
}

/// What the app, the CLI and the MCP server call (strand B).
pub trait ForcePushService: Send + Sync {
    fn protected(&self, worktree: &Path) -> Result<ProtectedBranches, AppError>;
    /// Writes `.git/gittailor/config`; [`ProtectedSource::Default`] removes the entries.
    fn set_protected(
        &self,
        worktree: &Path,
        protected: &ProtectedBranches,
    ) -> Result<ProtectedBranches, AppError>;
    fn plan(&self, worktree: &Path, request: &ForcePushRequest) -> Result<ForcePushPlan, AppError>;
    /// One operation; refused (nothing sent) when the remote moved since `expect`.
    fn push(
        &self,
        worktree: &Path,
        request: &ForcePushRequest,
    ) -> Result<OperationResult, AppError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_match_like_the_rules_say() {
        let p = ProtectedBranches::default_set();
        assert!(p.matches("main"));
        assert!(p.matches("master"));
        assert!(p.matches("release/1.0"));
        assert!(!p.matches("release/1.0/hotfix"));
        assert!(!p.matches("feature/main"));
        assert!(!p.matches("mainline"));
        let own = ProtectedBranches {
            patterns: vec!["prod-*".into(), "*/stable".into()],
            source: ProtectedSource::Repository,
        };
        assert!(own.matches("prod-eu"));
        assert!(own.matches("team/stable"));
        assert!(!own.matches("a/b/stable"));
    }
}

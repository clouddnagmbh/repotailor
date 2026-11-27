// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! The conflict radar (wave 2, strand D; interface only): an in-memory merge of the current
//! branch against its upstream, the default branch and open pull requests, before anything is
//! merged.
//!
//! The merge runs in an in-memory object store (the kit's `Repo::merge_forecast`): `.git` and
//! the working tree stay byte for byte the same. The radar opens no network connection: it
//! uses what the background fetch (wave 1, strand C) brought. It runs in the background after
//! `HEAD`, a target ref or the working copy changed (debounced), rests while an action runs
//! (`workspace::Activity`), and keeps its result in memory only.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tk_git_types::actions::GitMergeFile;

use crate::AppError;

/// What the current branch is compared with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ForecastTarget {
    /// The branch's upstream (what a pull merges).
    Upstream,
    /// `origin/HEAD`, else `main` or `master` (local or on `origin`).
    DefaultBranch,
    /// An open pull request whose head is present locally.
    PullRequest { number: u64, title: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictForecast {
    pub target: ForecastTarget,
    /// Full name of the other side (`refs/remotes/origin/main`, a review ref, …).
    pub reference: String,
    /// The commit of the current branch.
    pub ours: String,
    /// The commit of the other side.
    pub theirs: String,
    /// Their merge base; `None`: unrelated histories.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// Nothing comes in.
    pub up_to_date: bool,
    /// The current branch could move forward without a merge.
    pub fast_forward: bool,
    /// Every file both sides changed, with clean hunks and conflicts (kit's merge preview).
    pub files: Vec<GitMergeFile>,
    /// Files with at least one conflict.
    pub conflicts: u32,
    /// Files with uncommitted changes here that the other side changes too (a pull would stop).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uncommitted: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictRadar {
    /// The current branch (short name); `None`: detached or unborn (then no forecasts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub forecasts: Vec<ConflictForecast>,
    /// Unix seconds of the computation.
    pub computed: i64,
    /// A newer computation is running or due.
    #[serde(default)]
    pub pending: bool,
    /// Targets that could not be computed, plain words (never an error dialog).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
}

/// What the app, the CLI and the MCP server call (strand D).
pub trait ConflictRadarService: Send + Sync {
    /// The latest result (computes once if there is none yet).
    fn radar(&self, worktree: &Path) -> Result<ConflictRadar, AppError>;
    /// Computes again now.
    fn refresh(&self, worktree: &Path) -> Result<ConflictRadar, AppError>;
}

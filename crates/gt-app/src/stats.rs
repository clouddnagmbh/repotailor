// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Local statistics (wave 8, strand E; interface).
//!
//! Raw numbers from the local log, nothing else (docs/wellen/welle-8.md, section 8, decision 3 of
//! the project owner): no network, no account, no score and no ranking. Free shows commits per
//! day, per weekday and hour, per author and the churn per file; it never rates people or code.
//! All three reads only (`READ_ONLY`), run on a background thread and stop early when `cancel`
//! is set (the window cancels when the view closes).
//!
//! Rules for the body (strand E):
//! - Numbers equal `git shortlog -sne`, `git log --numstat` and `git log --format=%at` for the
//!   same range; merges count as commits, `--numstat` of a merge is empty.
//! - Lists are sorted by name or path, never by count (no ranking).
//! - A cancelled run answers [`AppError::invalid`] with the text "cancelled".
//! - Budget `stats_activity`: 1.5 s at 100 000 commits, the UI stays usable.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};

use crate::AppError;

/// The range and the folder the numbers are for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatsQuery {
    /// Only commits that touch this path (repository-relative with a leading `/`, a file or a
    /// folder); absent: the whole repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Author time from (inclusive), seconds since the epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<i64>,
    /// Author time until (exclusive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
}

/// Commits on one calendar day (UTC).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayCount {
    /// `YYYY-MM-DD`.
    pub day: String,
    pub commits: u32,
}

/// When commits happened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityStats {
    pub total: u32,
    /// Days with at least one commit, oldest first.
    pub days: Vec<DayCount>,
    /// Commits per weekday, Monday first (UTC).
    pub weekdays: [u32; 7],
    /// Commits per hour of the day (UTC).
    pub hours: [u32; 24],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<i64>,
}

/// Commits of one author.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorCount {
    pub name: String,
    pub email: String,
    pub commits: u32,
}

/// Commits per author, sorted by name then email.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorStats {
    pub total: u32,
    pub authors: Vec<AuthorCount>,
}

/// What happened to one file in the range.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileChurn {
    /// Repository-relative path with a leading `/`.
    pub path: String,
    /// Commits that changed it.
    pub commits: u32,
    pub added: u64,
    pub removed: u64,
    /// Author time of the newest change, seconds since the epoch.
    pub last_change: i64,
}

/// Changes per file, sorted by path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChurnStats {
    pub files: Vec<FileChurn>,
}

/// What the desktop calls (strand E).
pub trait StatsService: Send + Sync {
    fn activity(
        &self,
        worktree: &Path,
        query: &StatsQuery,
        cancel: &AtomicBool,
    ) -> Result<ActivityStats, AppError>;
    fn authors(
        &self,
        worktree: &Path,
        query: &StatsQuery,
        cancel: &AtomicBool,
    ) -> Result<AuthorStats, AppError>;
    fn churn(
        &self,
        worktree: &Path,
        query: &StatsQuery,
        cancel: &AtomicBool,
    ) -> Result<ChurnStats, AppError>;
}

/// The statistics.
#[derive(Debug, Default, Clone, Copy)]
pub struct Stats;

impl StatsService for Stats {
    fn activity(
        &self,
        _: &Path,
        _: &StatsQuery,
        _: &AtomicBool,
    ) -> Result<ActivityStats, AppError> {
        Err(AppError::coming(8, "E", "Statistics"))
    }
    fn authors(&self, _: &Path, _: &StatsQuery, _: &AtomicBool) -> Result<AuthorStats, AppError> {
        Err(AppError::coming(8, "E", "Statistics"))
    }
    fn churn(&self, _: &Path, _: &StatsQuery, _: &AtomicBool) -> Result<ChurnStats, AppError> {
        Err(AppError::coming(8, "E", "Statistics"))
    }
}

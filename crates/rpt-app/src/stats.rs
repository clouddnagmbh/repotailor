// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Local statistics (wave 8, strand E).
//!
//! Raw numbers from the local log, nothing else (docs/wellen/welle-8.md, section 8, decision 3 of
//! the project owner): no network, no account, no score and no ranking. Free shows commits per
//! day, per weekday and hour, per author and the churn per file; it never rates people or code.
//! All three reads only (`READ_ONLY`), run on a background thread and stop early when `cancel`
//! is set (the window cancels when the view closes).
//!
//! Rules of the body:
//! - The range is the history of `HEAD`. A path restricts it like `git log -- <path>` does,
//!   including its history simplification (a merge that is TREESAME to a parent follows that
//!   parent only). Numbers equal `git shortlog -sne`, `git log --numstat --no-renames` and
//!   `git log --format=%at` for the same range (tests/stats.rs compares them with real git);
//!   merges count as commits, the numstat of a merge is empty. `since` and `until` filter on the
//!   *author* time (git's own `--since` uses the committer time).
//! - Churn has no rename detection (`--no-renames`), submodule entries are left out, a binary or
//!   a very large file counts no lines (git prints `-`), and it looks at the newest
//!   [`CHURN_MAX_COMMITS`] commits only (`truncated` says so).
//! - Lists are sorted by name or path, never by count (no ranking).
//! - A cancelled run answers [`AppError::invalid`] with the text "cancelled" and leaves nothing.
//! - Budget `stats_activity`: 1.5 s at 100 000 commits (release); the window runs it on a
//!   blocking thread and cancels it when the view closes.

use std::path::Path;
use std::sync::atomic::AtomicBool;

mod walk;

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
    /// More commits matched than [`CHURN_MAX_COMMITS`]; the numbers are of the newest ones.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

/// Days of the summary sparkline of a tab (4 weeks).
pub const TAB_ACTIVITY_DAYS: usize = 28;

/// Commits per day of the last [`TAB_ACTIVITY_DAYS`] days (UTC), for the sparkline of a tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabActivity {
    /// Commits in the window.
    pub total: u32,
    /// Exactly [`TAB_ACTIVITY_DAYS`] numbers, oldest first; the last one is the day of `now`.
    pub days: Vec<u32>,
}

/// The commits per day of the 28 days that end with the (UTC) day of `now` (seconds since the
/// epoch), counted like [`StatsService::activity`] with `since` = start of that window.
pub fn tab_activity(
    worktree: &Path,
    now: i64,
    cancel: &AtomicBool,
) -> Result<TabActivity, AppError> {
    const DAY: i64 = 86_400;
    let today = now.div_euclid(DAY);
    let first = today - (TAB_ACTIVITY_DAYS as i64 - 1);
    let query = StatsQuery {
        since: Some(first * DAY),
        until: Some((today + 1) * DAY),
        ..StatsQuery::default()
    };
    let stats = Stats.activity(worktree, &query, cancel)?;
    let mut days = vec![0u32; TAB_ACTIVITY_DAYS];
    for d in &stats.days {
        if let Some(n) = day_number(&d.day)
            && n >= first
            && let Some(slot) = days.get_mut((n - first) as usize)
        {
            *slot += d.commits;
        }
    }
    Ok(TabActivity {
        total: days.iter().sum(),
        days,
    })
}

/// Days since the epoch of `YYYY-MM-DD` (civil calendar).
fn day_number(day: &str) -> Option<i64> {
    let mut f = day.split('-');
    let y: i64 = f.next()?.parse().ok()?;
    let m: i64 = f.next()?.parse().ok()?;
    let d: i64 = f.next()?.parse().ok()?;
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// What the desktop calls.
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

/// The most commits churn looks at (the newest ones that match).
pub const CHURN_MAX_COMMITS: usize = 20_000;

/// The statistics.
#[derive(Debug, Default, Clone, Copy)]
pub struct Stats;

impl StatsService for Stats {
    fn activity(
        &self,
        worktree: &Path,
        query: &StatsQuery,
        cancel: &AtomicBool,
    ) -> Result<ActivityStats, AppError> {
        walk::activity(worktree, query, cancel)
    }
    fn authors(
        &self,
        worktree: &Path,
        query: &StatsQuery,
        cancel: &AtomicBool,
    ) -> Result<AuthorStats, AppError> {
        walk::authors(worktree, query, cancel)
    }
    fn churn(
        &self,
        worktree: &Path,
        query: &StatsQuery,
        cancel: &AtomicBool,
    ) -> Result<ChurnStats, AppError> {
        walk::churn(worktree, query, cancel)
    }
}

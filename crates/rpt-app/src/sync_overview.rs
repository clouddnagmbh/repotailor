// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Remote versus local, at a glance (wave 8, strand D; interface).
//!
//! The data behind the sync cluster of the context bar and its popover
//! (docs/wellen/welle-8.md, section 7): how far the branch is ahead of and behind its upstream,
//! the commits of both sides, the common base and the files both sides touched (the red ones in
//! the diverged picture). One read (`READ_ONLY`); fetch, pull and push are the existing actions
//! of the `Writer`; the preview of an option is the existing dry run.
//!
//! Rules for the body (strand D):
//! - `ahead` and `behind` equal `git rev-list --left-right --count <branch>...<upstream>`, `base`
//!   equals `git merge-base`. No network: the numbers are those of the last fetch (`fetched_at`).
//! - `incoming` and `outgoing` list at most [`MAX_COMMITS`] commits, newest first; the rest is
//!   `ahead - outgoing.len()` (the window writes "+800").
//! - `touched_both` is empty unless the branch has diverged.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::AppError;

/// The most commits listed on each side.
pub const MAX_COMMITS: usize = 200;

/// A commit in a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitBrief {
    /// Full object id.
    pub id: String,
    pub summary: String,
    pub author: String,
    /// Author time, seconds since the epoch.
    pub unix: i64,
}

/// The state of one branch against its upstream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncOverview {
    /// The branch (the checked-out one unless asked for another); empty while `HEAD` is detached.
    pub branch: String,
    /// The branch it tracks; absent: no upstream ("Publish branch").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// Commits only the upstream has (`↓`), newest first, at most [`MAX_COMMITS`].
    pub incoming: Vec<CommitBrief>,
    /// Commits only the branch has (`↑`), newest first, at most [`MAX_COMMITS`].
    pub outgoing: Vec<CommitBrief>,
    /// The merge base of both sides (full id); absent without upstream or common history.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// Repository-relative paths (leading `/`) changed on both sides since the base.
    pub touched_both: Vec<String>,
    /// When the upstream was last fetched, seconds since the epoch; absent: never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetched_at: Option<i64>,
}

/// What the desktop calls (strand D).
pub trait SyncOverviewService: Send + Sync {
    /// The state of `branch` (`None`: the checked-out one) against its upstream. Reads only.
    fn overview(&self, worktree: &Path, branch: Option<&str>) -> Result<SyncOverview, AppError> {
        self.overview_against(worktree, branch, None)
    }

    /// The same shape for any two revisions: `branch` against `against` instead of its upstream
    /// (the compare view; `against` absent is `overview`). `ahead` are the commits only
    /// `branch` has, `behind` those only `against` has, like `git log against..branch` and
    /// `git log branch..against`.
    fn overview_against(
        &self,
        worktree: &Path,
        branch: Option<&str>,
        against: Option<&str>,
    ) -> Result<SyncOverview, AppError>;
}

/// The sync overview.
#[derive(Debug, Default, Clone, Copy)]
pub struct SyncOverviews;

fn gx<E: std::fmt::Display>(e: E) -> AppError {
    AppError::Git {
        message: e.to_string(),
    }
}

/// The tracking ref (full name) of `branch`'s upstream from `branch.<n>.remote`/`.merge` and the
/// remote's fetch refspecs; `None`: no upstream configured.
fn upstream_ref(repo: &gix::Repository, branch: &str) -> Option<String> {
    let cfg = repo.config_snapshot();
    let remote = cfg
        .string(format!("branch.{branch}.remote").as_str())?
        .to_string();
    let merge = cfg
        .string(format!("branch.{branch}.merge").as_str())?
        .to_string();
    if remote == "." {
        return Some(merge);
    }
    let mut specs: Vec<String> = cfg
        .plumbing()
        .strings(format!("remote.{remote}.fetch").as_str())
        .map(|v| v.into_iter().map(|s| s.to_string()).collect())
        .unwrap_or_default();
    if specs.is_empty() {
        specs.push(format!("+refs/heads/*:refs/remotes/{remote}/*"));
    }
    for spec in specs {
        let spec = spec.trim_start_matches('+');
        let Some((src, dst)) = spec.split_once(':') else {
            continue;
        };
        let mapped = match (src.split_once('*'), dst.split_once('*')) {
            (Some((sp, ss)), Some((dp, ds))) => merge
                .strip_prefix(sp)
                .and_then(|m| m.strip_suffix(ss))
                .map(|m| format!("{dp}{m}{ds}")),
            (None, None) if src == merge => Some(dst.to_owned()),
            _ => None,
        };
        if mapped.is_some() {
            return mapped;
        }
    }
    None
}

fn short(full: &str) -> String {
    full.strip_prefix("refs/remotes/")
        .or_else(|| full.strip_prefix("refs/heads/"))
        .unwrap_or(full)
        .to_owned()
}

fn tip(repo: &gix::Repository, name: &str) -> Result<gix::ObjectId, AppError> {
    let id = repo.rev_parse_single(name).map_err(|_| AppError::Invalid {
        message: format!("“{name}” is not a branch or commit of this repository."),
    })?;
    Ok(id.object().map_err(gx)?.peel_to_commit().map_err(gx)?.id)
}

/// Commits reachable from `tip` but not from `hidden`: the first [`MAX_COMMITS`] newest first and
/// the total.
fn exclusive(
    repo: &gix::Repository,
    tip: gix::ObjectId,
    hidden: gix::ObjectId,
) -> Result<(Vec<CommitBrief>, u32), AppError> {
    let walk = repo
        .rev_walk([tip])
        .with_hidden([hidden])
        .sorting(gix::revision::walk::Sorting::ByCommitTime(
            gix::traverse::commit::simple::CommitTimeOrder::NewestFirst,
        ))
        .all()
        .map_err(gx)?;
    let mut list = Vec::new();
    let mut total = 0u32;
    for info in walk {
        let id = info.map_err(gx)?.id;
        total = total.saturating_add(1);
        if list.len() < MAX_COMMITS {
            list.push(brief(repo, id)?);
        }
    }
    Ok((list, total))
}

fn brief(repo: &gix::Repository, id: gix::ObjectId) -> Result<CommitBrief, AppError> {
    let commit = repo.find_commit(id).map_err(gx)?;
    let message = commit.message().map_err(gx)?;
    let author = commit.author().map_err(gx)?;
    Ok(CommitBrief {
        id: id.to_string(),
        summary: message.summary().to_string(),
        author: author.name.to_string(),
        unix: author.time().map(|t| t.seconds).unwrap_or(0),
    })
}

/// When the remote was last fetched: `FETCH_HEAD` in the common directory, else the tracking
/// ref's own file.
fn fetched_at(repo: &gix::Repository, tracking: &str) -> Option<i64> {
    let secs = |p: std::path::PathBuf| {
        std::fs::metadata(p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .and_then(|d| i64::try_from(d.as_secs()).ok())
    };
    let common = repo.common_dir().to_path_buf();
    secs(common.join("FETCH_HEAD")).or_else(|| secs(common.join(tracking)))
}

/// Files changed on both sides since `base` (leading `/`, sorted).
fn touched_both(
    worktree: &Path,
    base: gix::ObjectId,
    mine: gix::ObjectId,
    theirs: gix::ObjectId,
) -> Result<Vec<String>, AppError> {
    let kit = crate::git::open(worktree)?;
    let base = base.to_string();
    let paths = |to: gix::ObjectId| -> Result<std::collections::BTreeSet<String>, AppError> {
        Ok(kit
            .changes(Some(&base), &to.to_string())?
            .into_iter()
            .map(|f| {
                if f.path.starts_with('/') {
                    f.path
                } else {
                    format!("/{}", f.path)
                }
            })
            .collect())
    };
    let (a, b) = (paths(mine)?, paths(theirs)?);
    Ok(a.intersection(&b).cloned().collect())
}

impl SyncOverviewService for SyncOverviews {
    fn overview_against(
        &self,
        worktree: &Path,
        branch: Option<&str>,
        against: Option<&str>,
    ) -> Result<SyncOverview, AppError> {
        let repo = gix::open(worktree).map_err(gx)?;
        let name = match branch {
            Some(b) => b.to_owned(),
            None => repo
                .head_name()
                .map_err(gx)?
                .map(|n| short(&n.as_bstr().to_string()))
                .unwrap_or_default(),
        };
        let empty = |branch: String, upstream: Option<String>| SyncOverview {
            branch,
            upstream,
            ahead: 0,
            behind: 0,
            incoming: Vec::new(),
            outgoing: Vec::new(),
            base: None,
            touched_both: Vec::new(),
            fetched_at: None,
        };
        if name.is_empty() && branch.is_none() {
            return Ok(empty(name, None));
        }
        let (other, tracking) = match against {
            Some(a) => (Some(a.to_owned()), None),
            None => match upstream_ref(&repo, &name) {
                Some(full) => {
                    let exists = repo.try_find_reference(full.as_str()).ok().flatten();
                    (exists.map(|_| short(&full)), Some(full))
                }
                None => (None, None),
            },
        };
        let Some(other) = other else {
            return Ok(empty(name, None));
        };
        let mine = tip(&repo, &name)?;
        let theirs = tip(&repo, &other)?;
        let (outgoing, ahead) = exclusive(&repo, mine, theirs)?;
        let (incoming, behind) = exclusive(&repo, theirs, mine)?;
        let base = repo
            .merge_base(mine, theirs)
            .ok()
            .flatten()
            .map(|id| id.detach());
        let both = match base {
            Some(base) if ahead > 0 && behind > 0 => touched_both(worktree, base, mine, theirs)?,
            _ => Vec::new(),
        };
        Ok(SyncOverview {
            branch: name,
            fetched_at: tracking.as_deref().and_then(|t| fetched_at(&repo, t)),
            upstream: Some(other),
            ahead,
            behind,
            incoming,
            outgoing,
            base: base.map(|b| b.to_string()),
            touched_both: both,
        })
    }
}

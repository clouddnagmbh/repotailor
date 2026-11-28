// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Branch candidates for a cleanup: merged into the default branch (`git branch --merged`),
//! upstream gone (`: gone]` in `git branch -vv`), tip older than N days. Reads only.

use std::collections::BTreeSet;
use std::path::Path;

use gix::ObjectId;

use super::{
    BranchCandidate, BranchReason, BranchReport, DEFAULT_STALE_DAYS, KeptBranch, KeptReason, gx,
};
use crate::AppError;

/// A local branch as the scan sees it.
pub(super) struct Local {
    pub name: String,
    pub tip: ObjectId,
}

pub(super) fn open(worktree: &Path) -> Result<gix::Repository, AppError> {
    gix::open(worktree).map_err(gx)
}

pub(super) fn locals(repo: &gix::Repository) -> Result<Vec<Local>, AppError> {
    let mut out = Vec::new();
    for r in repo
        .references()
        .map_err(gx)?
        .local_branches()
        .map_err(gx)?
    {
        let mut r = r.map_err(gx)?;
        let name = r.name().shorten().to_string();
        if let Ok(id) = r.peel_to_id() {
            out.push(Local {
                name,
                tip: id.detach(),
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// The tips of every ref outside `refs/repotailor/` (and `refs/requesttailor/`) that is not one
/// of `skip` (full names), plus `HEAD`: what "on another branch" means.
pub(super) fn other_tips(
    repo: &gix::Repository,
    skip: &BTreeSet<String>,
) -> Result<Vec<ObjectId>, AppError> {
    let mut out = Vec::new();
    for r in repo.references().map_err(gx)?.all().map_err(gx)? {
        let mut r = r.map_err(gx)?;
        let name = r.name().as_bstr().to_string();
        if name.starts_with("refs/repotailor/")
            || name.starts_with("refs/requesttailor/")
            || skip.contains(&name)
        {
            continue;
        }
        if let Ok(id) = r.peel_to_id()
            && let Ok(o) = repo.find_object(id.detach())
            && let Ok(c) = o.peel_to_commit()
        {
            out.push(c.id);
        }
    }
    if let Ok(id) = repo.head_id() {
        let head_ref = repo
            .head_name()
            .ok()
            .flatten()
            .map(|n| n.as_bstr().to_string());
        // A branch checked out is named by its ref (and may be in `skip`); a detached HEAD is
        // only itself.
        if head_ref.is_none() {
            out.push(id.detach());
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// Commits reachable from `tips` but from none of `hidden`.
pub(super) fn exclusive(
    repo: &gix::Repository,
    tips: &[ObjectId],
    hidden: &[ObjectId],
) -> Result<Vec<ObjectId>, AppError> {
    if tips.is_empty() {
        return Ok(Vec::new());
    }
    let walk = repo
        .rev_walk(tips.iter().copied())
        .with_hidden(hidden.iter().copied())
        .all()
        .map_err(gx)?;
    let mut out = Vec::new();
    for c in walk {
        out.push(c.map_err(gx)?.id);
    }
    Ok(out)
}

fn commit_time(repo: &gix::Repository, id: ObjectId) -> Result<i64, AppError> {
    let c = repo.find_commit(id).map_err(gx)?;
    Ok(c.committer().map_err(gx)?.time().map_err(gx)?.seconds)
}

/// The tracking ref (full name) of `branch`'s upstream, from `branch.<n>.remote`/`.merge` and
/// the remote's fetch refspecs; `None`: no upstream configured (or one on this repository).
fn upstream_ref(repo: &gix::Repository, branch: &str) -> Option<(String, String)> {
    let cfg = repo.config_snapshot();
    let remote = cfg
        .string(format!("branch.{branch}.remote").as_str())?
        .to_string();
    let merge = cfg
        .string(format!("branch.{branch}.merge").as_str())?
        .to_string();
    if remote == "." {
        return None;
    }
    let specs: Vec<String> = cfg
        .plumbing()
        .strings(format!("remote.{remote}.fetch").as_str())
        .map(|v| v.into_iter().map(|s| s.to_string()).collect())
        .unwrap_or_default();
    let specs = if specs.is_empty() {
        vec![format!("+refs/heads/*:refs/remotes/{remote}/*")]
    } else {
        specs
    };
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
        if let Some(full) = mapped {
            let short = full
                .strip_prefix("refs/remotes/")
                .unwrap_or(&full)
                .to_owned();
            return Some((full, short));
        }
    }
    None
}

/// `(shown name, exists)` of the upstream of `branch`.
pub(super) fn upstream(repo: &gix::Repository, branch: &str) -> Option<(String, bool)> {
    let (full, short) = upstream_ref(repo, branch)?;
    let exists = repo
        .try_find_reference(full.as_str())
        .ok()
        .flatten()
        .is_some();
    Some((short, exists))
}

/// The default branch as the kit finds it, as `(name to show, tip)`: a local branch by its
/// short name, a remote-tracking one as `origin/main`.
fn default_target(
    repo: &gix::Repository,
    worktree: &Path,
) -> Result<Option<(String, ObjectId, bool)>, AppError> {
    let kit = crate::git::open(worktree)?;
    let Some(full) = kit.default_branch()? else {
        return Ok(None);
    };
    let local = full.starts_with("refs/heads/");
    let short = full
        .strip_prefix("refs/heads/")
        .or_else(|| full.strip_prefix("refs/remotes/"))
        .unwrap_or(&full)
        .to_owned();
    let mut r = repo.find_reference(full.as_str()).map_err(gx)?;
    Ok(Some((short, r.peel_to_id().map_err(gx)?.detach(), local)))
}

/// The branches checked out: `(current, elsewhere)` by short name.
fn checked_out(worktree: &Path) -> (Option<String>, BTreeSet<String>) {
    let me = crate::worktree::simplify(
        std::fs::canonicalize(worktree).unwrap_or_else(|_| worktree.to_path_buf()),
    );
    let mut current = None;
    let mut elsewhere = BTreeSet::new();
    for wt in crate::workspace::worktrees(worktree).unwrap_or_default() {
        let Some(branch) = wt.branch else { continue };
        if std::path::Path::new(&wt.path) == me {
            current = Some(branch);
        } else {
            elsewhere.insert(branch);
        }
    }
    (current, elsewhere)
}

/// Everything the cleanup needs to know about the branches, at time `now`.
pub fn report(
    worktree: &Path,
    stale_days: Option<u32>,
    now: i64,
) -> Result<BranchReport, AppError> {
    let repo = open(worktree)?;
    let stale_days = stale_days.unwrap_or(DEFAULT_STALE_DAYS);
    let kit = crate::git::open(worktree)?;
    let protected = crate::lease::ProtectedBranches {
        patterns: crate::lease::patterns(&kit),
        source: crate::lease::ProtectedSource::Default,
    };
    let default = default_target(&repo, worktree)?;
    let default_local = default
        .as_ref()
        .filter(|(_, _, local)| *local)
        .map(|(n, _, _)| n.clone());
    let (current, elsewhere) = checked_out(worktree);
    let locals = locals(&repo)?;

    let mut candidates = Vec::new();
    let mut kept = Vec::new();
    for b in &locals {
        let mut reasons = Vec::new();
        if let Some((into, tip, _)) = &default
            && exclusive(&repo, &[b.tip], &[*tip])?.is_empty()
        {
            reasons.push(BranchReason::Merged { into: into.clone() });
        }
        let up = upstream(&repo, &b.name);
        if let Some((name, false)) = &up {
            reasons.push(BranchReason::Gone {
                upstream: name.clone(),
            });
        }
        let time = commit_time(&repo, b.tip)?;
        if stale_days > 0 {
            let days = ((now - time).max(0) / 86_400) as u32;
            if days >= stale_days {
                reasons.push(BranchReason::Stale { days });
            }
        }
        if reasons.is_empty() {
            continue;
        }
        let why = if protected.matches(&b.name) || default_local.as_deref() == Some(&b.name) {
            Some(KeptReason::Protected)
        } else if current.as_deref() == Some(&b.name) {
            Some(KeptReason::Current)
        } else if elsewhere.contains(&b.name) {
            Some(KeptReason::CheckedOut)
        } else {
            None
        };
        if let Some(why) = why {
            kept.push(KeptBranch {
                name: b.name.clone(),
                why,
            });
            continue;
        }
        let skip = BTreeSet::from([format!("refs/heads/{}", b.name)]);
        let unique = exclusive(&repo, &[b.tip], &other_tips(&repo, &skip)?)?.len();
        candidates.push(BranchCandidate {
            name: b.name.clone(),
            tip: b.tip.to_string(),
            time,
            reasons,
            upstream: up.map(|(n, _)| n),
            unique_commits: unique as u32,
        });
    }
    Ok(BranchReport {
        default_branch: default.map(|(n, _, _)| n),
        candidates,
        kept,
    })
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The branch list of the quick switcher (wave 8, strand B; interface).
//!
//! One read: every local branch and every remote branch without a local counterpart, with what the
//! switcher shows in a row (docs/wellen/welle-8.md, section 5): ahead/behind against the upstream,
//! the parked-changes dot, when the branch was last used and who made its last commit. It only
//! reads (`READ_ONLY`); switching and creating a branch are the existing `git_*` actions of the
//! `Writer`, with plan, backup ref and undo.
//!
//! Rules for the body (strand B):
//! - Everything is computed locally from refs, the reflog of `HEAD` and the object store; no
//!   network. Ahead/behind equals `git rev-list --left-right --count <branch>...<upstream>`.
//! - `last_used` is the newest time `HEAD` was moved to the branch (reflog), `None` if never.
//! - `parked` is the number of files in the parked changes of the branch (wave 2), `None` if none.
//! - The order is the one of the switcher without input: the previous branch, the ten most
//!   recently used, local branches by last commit time, remote branches. The Rust side only
//!   sorts by that rule; filtering stays in the window (budget `branch_switcher`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use tk_git_types::graph::GitRefKind;

use crate::AppError;

/// Where a branch lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BranchKind {
    Local,
    /// A remote-tracking branch without a local branch of the same name; switching to it creates
    /// the tracking branch in one step.
    Remote,
}

/// The newest commit of a branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastCommit {
    /// Author time, seconds since the epoch.
    pub unix: i64,
    pub author: String,
}

/// One row of the branch switcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchOverview {
    /// Short name (`feature/x`, `origin/feature/x` for a remote branch).
    pub name: String,
    pub kind: BranchKind,
    /// The branch it tracks (`origin/main`), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    /// Commits the branch has that the upstream lacks (0 without upstream).
    pub ahead: u32,
    /// Commits the upstream has that the branch lacks.
    pub behind: u32,
    /// Files in the parked changes of this branch (wave 2); absent: nothing parked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parked: Option<u32>,
    /// When `HEAD` was last moved to this branch, seconds since the epoch; absent: never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used: Option<i64>,
    pub last_commit: LastCommit,
    /// This is the checked-out branch.
    pub current: bool,
    /// The branch `git switch -` would go to (the last other branch `HEAD` was on). At most one
    /// row, always the first; absent on all others.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub previous: bool,
}

/// What the desktop calls (strand B).
pub trait BranchesService: Send + Sync {
    /// All rows of the switcher, in the order of the rule above. Reads only.
    fn list(&self, worktree: &Path) -> Result<Vec<BranchOverview>, AppError>;
}

/// How many branches count as "recently used" and come before the rest.
pub const RECENT: usize = 10;

/// The branch list.
#[derive(Debug, Default, Clone, Copy)]
pub struct Branches;

impl BranchesService for Branches {
    fn list(&self, worktree: &Path) -> Result<Vec<BranchOverview>, AppError> {
        list(worktree)
    }
}

fn gx(e: impl std::fmt::Display) -> AppError {
    AppError::Git {
        message: format!("Cannot read the branches: {e}"),
    }
}

/// One checkout line of the `HEAD` reflog: where `HEAD` went to, and (Git writes it, the kit
/// does not) where it came from.
struct Move {
    from: Option<String>,
    to: String,
    time: i64,
}

/// `checkout: moving from A to B` (Git) or `checkout: moving to B` (the kit), newest first.
fn moves(repo: &gix::Repository) -> Result<Vec<Move>, AppError> {
    let Some(head) = repo.try_find_reference("HEAD").map_err(gx)? else {
        return Ok(Vec::new());
    };
    let mut log = head.log_iter();
    let Some(lines) = log.rev().map_err(gx)? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for line in lines {
        let line = line.map_err(gx)?;
        let message = line.message.to_string();
        let Some(rest) = message.trim().strip_prefix("checkout: moving ") else {
            continue;
        };
        let (from, to) = match rest.strip_prefix("from ") {
            Some(r) => match r.rsplit_once(" to ") {
                Some((f, t)) => (Some(f.to_owned()), t.to_owned()),
                None => continue,
            },
            None => match rest.strip_prefix("to ") {
                Some(t) => (None, t.to_owned()),
                None => continue,
            },
        };
        out.push(Move {
            from,
            to,
            time: line.signature.time.seconds,
        });
    }
    Ok(out)
}

/// The author and time of the newest commit of a ref.
fn last_commit(repo: &gix::Repository, id: &str) -> LastCommit {
    let unknown = LastCommit {
        unix: 0,
        author: String::new(),
    };
    let Ok(id) = gix::ObjectId::from_hex(id.as_bytes()) else {
        return unknown;
    };
    let Ok(commit) = repo.find_commit(id) else {
        return unknown;
    };
    let Ok(author) = commit.author() else {
        return unknown;
    };
    LastCommit {
        unix: author.time().map_or(0, |t| t.seconds),
        author: author.name.to_string(),
    }
}

fn list(worktree: &Path) -> Result<Vec<BranchOverview>, AppError> {
    let refs = crate::git::read::refs(worktree)?;
    let repo = gix::open(worktree).map_err(gx)?;
    let moves = moves(&repo)?;
    let parked: BTreeMap<String, u32> = crate::parking::parked_in(worktree)?
        .into_iter()
        .filter(|p| !p.files.is_empty())
        .map(|p| (p.branch, u32::try_from(p.files.len()).unwrap_or(u32::MAX)))
        .collect();

    let locals: BTreeSet<&str> = refs
        .iter()
        .filter(|r| r.kind == GitRefKind::Local)
        .map(|r| r.name.as_str())
        .collect();
    // A remote branch is "taken" when a local branch has its name without the remote, or tracks it.
    let tracked: BTreeSet<&str> = refs.iter().filter_map(|r| r.upstream.as_deref()).collect();

    let current = refs
        .iter()
        .find(|r| r.kind == GitRefKind::Local && r.current)
        .map(|r| r.name.as_str());

    // When `HEAD` was last moved to each branch, newest entry wins.
    let mut used: BTreeMap<&str, i64> = BTreeMap::new();
    for m in &moves {
        used.entry(m.to.as_str()).or_insert(m.time);
    }
    // The branch `git switch -` goes to: the first place `HEAD` was before the current branch,
    // that still exists as a local branch.
    let previous = moves
        .iter()
        .flat_map(|m| [Some(m.to.as_str()), m.from.as_deref()])
        .flatten()
        .find(|name| Some(*name) != current && locals.contains(name))
        .map(str::to_owned);

    let mut rows = Vec::new();
    let mut commits: BTreeMap<String, LastCommit> = BTreeMap::new();
    for r in &refs {
        match r.kind {
            GitRefKind::Local => {}
            GitRefKind::Remote => {
                let counterpart = r
                    .name
                    .split_once('/')
                    .is_some_and(|(_, short)| locals.contains(short));
                if counterpart || tracked.contains(r.name.as_str()) {
                    continue;
                }
            }
            GitRefKind::Tag | GitRefKind::Head => continue,
        }
        let last = commits
            .entry(r.target.clone())
            .or_insert_with(|| last_commit(&repo, &r.target))
            .clone();
        let local = r.kind == GitRefKind::Local;
        rows.push(BranchOverview {
            name: r.name.clone(),
            kind: if local {
                BranchKind::Local
            } else {
                BranchKind::Remote
            },
            upstream: r.upstream.clone(),
            ahead: if local { r.ahead } else { 0 },
            behind: if local { r.behind } else { 0 },
            parked: if local {
                parked.get(&r.name).copied()
            } else {
                None
            },
            last_used: if local {
                used.get(r.name.as_str()).copied()
            } else {
                None
            },
            last_commit: last,
            current: r.current,
            previous: previous.as_deref() == Some(r.name.as_str()) && local,
        });
    }

    // The order of the switcher without input: the previous branch, the most recently used,
    // local branches by last commit, remote branches by last commit; names settle ties.
    let by_commit = |a: &BranchOverview, b: &BranchOverview| {
        b.last_commit
            .unix
            .cmp(&a.last_commit.unix)
            .then_with(|| a.name.cmp(&b.name))
    };
    let (mut recent, mut rest): (Vec<_>, Vec<_>) = rows
        .into_iter()
        .partition(|r| r.kind == BranchKind::Local && !r.previous && r.last_used.is_some());
    recent.sort_by(|a, b| b.last_used.cmp(&a.last_used).then_with(|| by_commit(a, b)));
    // What is beyond the tenth recent one sorts with the other local branches.
    rest.extend(recent.split_off(recent.len().min(RECENT)));
    rest.sort_by(|a, b| {
        (a.kind == BranchKind::Remote)
            .cmp(&(b.kind == BranchKind::Remote))
            .then_with(|| by_commit(a, b))
    });
    let (mut first, rest): (Vec<_>, Vec<_>) = rest.into_iter().partition(|r| r.previous);
    first.extend(recent);
    first.extend(rest);
    Ok(first)
}

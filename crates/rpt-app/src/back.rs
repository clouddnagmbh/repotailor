// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! "Back" (wave 8): the branch the worktree was on before the current one, and the switch to it.
//!
//! The previous branch is what Git's `@{-1}` names: the "from" of the newest
//! `checkout: moving from X to Y` entry of the `HEAD` reflog (the entries `git` writes and those
//! the kit writes for a switch are the same). Going back is the normal switch through the
//! [`Writer`], so parking of uncommitted changes, hooks, protected branches and undo all apply.
//! Like `git checkout -` (and unlike `git switch -`, which refuses) a commit the worktree was
//! detached on is a valid place to go back to; the switch then detaches `HEAD`.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tk_git_types::actions::{GitAction, GitActionResult};

use crate::AppError;
use crate::sync::Writer;

/// How many reflog entries are looked at.
const SCAN: u32 = 1000;

/// Where "Back" goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviousBranch {
    /// The branch name, or the abbreviated commit id when `detached`.
    pub name: String,
    /// The worktree was on a commit, not a branch (`name` is its short id).
    pub detached: bool,
    /// What `switch_back` switches to: the branch name or the full commit id.
    pub target: String,
    /// The branch (or commit) is still there; if not, going back is refused.
    pub exists: bool,
}

fn is_oid(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// One `checkout` entry of the `HEAD` reflog. Git writes `moving from X to Y`; the kit writes
/// `moving to Y` (the place left is then the `to` of the move before, see [`previous`]).
struct Move {
    from: Option<String>,
    to: String,
    /// `HEAD` before the move.
    old: Option<String>,
}

fn parse_move(message: &str, old: Option<&String>) -> Option<Move> {
    let rest = message.strip_prefix("checkout: moving ")?;
    let (from, to) = match rest.strip_prefix("from ") {
        Some(r) => {
            let (from, to) = r.split_once(" to ")?;
            (Some(from.to_owned()), to)
        }
        None => (None, rest.strip_prefix("to ")?),
    };
    Some(Move {
        from,
        to: to.to_owned(),
        old: old.cloned(),
    })
}

fn place(worktree: &Path, name: String) -> Result<PreviousBranch, AppError> {
    if is_oid(&name) {
        let exists = crate::git::read::rev_parse(worktree, &name).is_ok();
        return Ok(PreviousBranch {
            name: name.chars().take(7).collect(),
            detached: true,
            target: name,
            exists,
        });
    }
    let exists = crate::git::read::branches(worktree)?
        .iter()
        .any(|b| !b.remote && b.name == name);
    Ok(PreviousBranch {
        name: name.clone(),
        detached: false,
        target: name,
        exists,
    })
}

/// The previous branch of `worktree`, `None` while it has not been anywhere else (or when the
/// reflog does not say where it came from).
pub fn previous(worktree: &Path) -> Result<Option<PreviousBranch>, AppError> {
    let log = crate::git::read::reflog(worktree, "HEAD", SCAN)?;
    let moves: Vec<Move> = log
        .iter()
        .filter_map(|e| parse_move(&e.message, e.old.as_ref()))
        .collect();
    let Some(newest) = moves.first() else {
        return Ok(None);
    };
    // `HEAD` is not where the newest move went: an undo or a restore (the kit's undo logs
    // nothing) took the worktree away from there, and going back is going there again.
    let current = gix::open(worktree)
        .ok()
        .and_then(|r| r.head_name().ok().flatten())
        .map(|n| n.shorten().to_string());
    if let Some(now) = &current
        && now != &newest.to
        && !is_oid(&newest.to)
        && crate::git::read::branches(worktree)?
            .iter()
            .any(|b| !b.remote && b.name == newest.to)
    {
        return place(worktree, newest.to.clone()).map(Some);
    }
    if let Some(from) = &newest.from {
        return place(worktree, from.clone()).map(Some);
    }
    // The kit's entry names only where it went. Where it came from is where the move before it
    // went; a detached place is the commit `HEAD` was on.
    let branches = crate::git::read::branches(worktree)?;
    let is_branch = |n: &str| branches.iter().any(|b| !b.remote && b.name == n);
    match moves.get(1) {
        Some(before) if is_branch(&before.to) => place(worktree, before.to.clone()).map(Some),
        Some(_) => match &newest.old {
            Some(old) => place(worktree, old.clone()).map(Some),
            None => Ok(None),
        },
        None => {
            // The first move this log knows: the branches that stood at the old commit.
            let Some(old) = &newest.old else {
                return Ok(None);
            };
            let mut at_old = Vec::new();
            for b in branches.iter().filter(|b| !b.remote) {
                if crate::git::read::rev_parse(worktree, &format!("refs/heads/{}", b.name))
                    .is_ok_and(|id| &id == old)
                {
                    at_old.push(b.name.clone());
                }
            }
            match at_old.as_slice() {
                [only] => place(worktree, only.clone()).map(Some),
                [] => place(worktree, old.clone()).map(Some),
                _ => Ok(None),
            }
        }
    }
}

/// Where `HEAD` was before a switch: what `git` writes as the "from" of its reflog line.
pub(crate) struct Left {
    place: String,
    oid: String,
    log_len: u64,
}

fn head_place(repo: &gix::Repository) -> Option<(String, String)> {
    let id = repo.head_id().ok()?.to_string();
    let place = match repo.head_name().ok()? {
        Some(name) => name.shorten().to_string(),
        None => id.clone(),
    };
    Some((place, id))
}

fn head_log(repo: &gix::Repository) -> std::path::PathBuf {
    repo.git_dir().join("logs").join("HEAD")
}

/// Whether `action` moves `HEAD` to another branch or commit (and the kit logs nothing for it).
pub(crate) fn is_switch(action: &GitAction) -> bool {
    matches!(
        action,
        GitAction::Switch { .. } | GitAction::CreateBranch { switch: true, .. }
    )
}

/// Seam in `Writer::apply_unhooked`, before the kit step of a switch.
pub(crate) fn before_switch(worktree: &Path) -> Option<Left> {
    let repo = gix::open(worktree).ok()?;
    let (place, oid) = head_place(&repo)?;
    let log_len = std::fs::metadata(head_log(&repo)).map_or(0, |m| m.len());
    Some(Left {
        place,
        oid,
        log_len,
    })
}

/// Seam after the kit step: appends the line Git writes for a switch,
/// `checkout: moving from X to Y`, to the `HEAD` reflog. The kit moves `HEAD` without logging,
/// so without this `git checkout -` on the command line and [`previous`] would not see the move
/// (principle 1: the repository tells the same story to Git and to the app). Best effort: a
/// reflog that cannot be written only costs the convenience.
pub(crate) fn after_switch(worktree: &Path, left: &Left) {
    let Ok(repo) = gix::open(worktree) else {
        return;
    };
    let path = head_log(&repo);
    // The kit may log itself one day: then there is nothing to add.
    if std::fs::metadata(&path).map_or(0, |m| m.len()) != left.log_len {
        return;
    }
    let Some((place, oid)) = head_place(&repo) else {
        return;
    };
    if place == left.place {
        return;
    }
    let who = repo
        .committer()
        .and_then(Result::ok)
        .map(|c| format!("{} <{}>", c.name, c.email))
        .unwrap_or_else(|| "RepoTailor <repotailor@localhost>".into());
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let line = format!(
        "{} {oid} {who} {now} +0000\tcheckout: moving from {} to {place}\n",
        left.oid, left.place
    );
    use std::io::Write as _;
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")));
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = file.write_all(line.as_bytes());
    }
}

/// Switches to the previous branch as one operation (the action `switch`, so uncommitted changes
/// are parked or carried exactly as for any switch, and the result can be undone).
pub fn switch_back(writer: &Writer<'_>, worktree: &Path) -> Result<GitActionResult, AppError> {
    let Some(prev) = previous(worktree)? else {
        return Err(AppError::Invalid {
            message: "There is no previous branch to go back to.".into(),
        });
    };
    if !prev.exists {
        let what = if prev.detached {
            format!("the commit {}", prev.name)
        } else {
            format!("The branch {}", prev.name)
        };
        return Err(AppError::Invalid {
            message: format!("{what} no longer exists, so there is nothing to go back to."),
        });
    }
    let on_it = gix::open(worktree)
        .ok()
        .and_then(|r| r.head_name().ok().flatten())
        .is_some_and(|n| !prev.detached && n.shorten() == prev.target.as_str());
    if on_it {
        return Err(AppError::Invalid {
            message: format!(
                "You are on {} already; there is no other place to go back to.",
                prev.name
            ),
        });
    }
    writer.apply(
        worktree,
        &GitAction::Switch {
            target: prev.target,
        },
    )
}

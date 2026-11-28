// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Checks a task against the repository: refs, history, trees, the index and the practice
//! remote are read; nothing is written. How the state was reached does not matter, so a task
//! solved with `git` on the command line counts like one solved with RepoTailor.

use std::collections::HashSet;
use std::path::Path;

use gix::ObjectId;

use super::lessons::{Check, Lesson};
use super::state::State;
use crate::AppError;

fn gx(e: impl std::fmt::Display) -> AppError {
    AppError::Git {
        message: e.to_string(),
    }
}

struct Ctx<'a> {
    worktree: &'a Path,
    repo: gix::Repository,
    remote: Option<gix::Repository>,
    state: &'a State,
}

impl Ctx<'_> {
    fn tip(&self, branch: &str) -> Result<Option<ObjectId>, AppError> {
        peel(&self.repo, &format!("refs/heads/{branch}"))
    }

    fn start_head(&self, branch: &str) -> Option<ObjectId> {
        self.state
            .start
            .heads
            .get(&format!("refs/heads/{branch}"))
            .and_then(|s| ObjectId::from_hex(s.as_bytes()).ok())
    }

    fn start_remote(&self, branch: &str) -> Option<ObjectId> {
        self.state
            .start
            .remote
            .get(&format!("refs/heads/{branch}"))
            .and_then(|s| ObjectId::from_hex(s.as_bytes()).ok())
    }

    fn ancestors(&self, tip: ObjectId) -> Result<HashSet<ObjectId>, AppError> {
        ancestors(&self.repo, tip)
    }

    /// The commits `tip` has that `other` does not, newest first by walk order.
    fn beyond(&self, tip: ObjectId, other: Option<ObjectId>) -> Result<Vec<ObjectId>, AppError> {
        let hidden = match other {
            Some(o) => self.ancestors(o)?,
            None => HashSet::new(),
        };
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut queue = vec![tip];
        while let Some(id) = queue.pop() {
            if hidden.contains(&id) || !seen.insert(id) {
                continue;
            }
            out.push(id);
            let commit = self.repo.find_commit(id).map_err(gx)?;
            queue.extend(commit.parent_ids().map(|p| p.detach()));
        }
        Ok(out)
    }

    fn tracking(&self, name: &str) -> Result<Option<ObjectId>, AppError> {
        peel(&self.repo, &format!("refs/remotes/{name}"))
    }

    fn blob_at(&self, tip: ObjectId, path: &str) -> Result<Option<Vec<u8>>, AppError> {
        let tree = self.repo.find_commit(tip).map_err(gx)?.tree().map_err(gx)?;
        match tree.lookup_entry_by_path(path).map_err(gx)? {
            Some(entry) if entry.mode().is_blob() => {
                Ok(Some(entry.object().map_err(gx)?.detach().data))
            }
            _ => Ok(None),
        }
    }

    fn merge_in_progress(&self) -> bool {
        self.worktree.join(".git").join("MERGE_HEAD").exists()
    }

    fn evaluate(&self, check: &Check) -> Result<bool, AppError> {
        Ok(match check {
            Check::All { checks } => {
                for c in checks {
                    if !self.evaluate(c)? {
                        return Ok(false);
                    }
                }
                true
            }
            Check::Any { checks } => {
                for c in checks {
                    if self.evaluate(c)? {
                        return Ok(true);
                    }
                }
                false
            }
            Check::Tracked { path } => {
                let in_index = match self.repo.open_index() {
                    Ok(index) => index.entry_by_path(path.as_str().into()).is_some(),
                    Err(_) => false,
                };
                in_index || self.head_has(path)?
            }
            Check::InBranch { branch, path } => match self.tip(branch)? {
                Some(tip) => self.blob_at(tip, path)?.is_some(),
                None => false,
            },
            Check::Published { branch } => {
                let (Some(remote), Some(local)) = (&self.remote, self.tip(branch)?) else {
                    return Ok(false);
                };
                peel(remote, &format!("refs/heads/{branch}"))? == Some(local)
            }
            Check::BranchExists { name } => self.tip(name)?.is_some(),
            Check::BranchMissing { name } => self.tip(name)?.is_none(),
            Check::AheadOfStart { branch, base } => {
                let (Some(tip), Some(start)) = (self.tip(branch)?, self.start_head(base)) else {
                    return Ok(false);
                };
                tip != start && self.ancestors(tip)?.contains(&start)
            }
            Check::Merged { branch, into } => {
                let (Some(b), Some(i)) = (self.tip(branch)?, self.tip(into)?) else {
                    return Ok(false);
                };
                // A branch that has not moved off where the target started has nothing to merge.
                self.start_head(into) != Some(b) && self.ancestors(i)?.contains(&b)
            }
            Check::MergeInProgress => self.merge_in_progress(),
            Check::ConflictsResolved => match self.repo.open_index() {
                Ok(index) => !index.entries().iter().any(|e| e.stage_raw() != 0),
                Err(_) => false,
            },
            Check::HeadFile {
                path,
                contains,
                lacks,
            } => {
                let Some(head) = self.repo.head_id().ok().map(|i| i.detach()) else {
                    return Ok(false);
                };
                let Some(bytes) = self.blob_at(head, path)? else {
                    return Ok(false);
                };
                let text = String::from_utf8_lossy(&bytes);
                contains.iter().all(|t| text.contains(t.as_str()))
                    && !lacks.iter().any(|t| text.contains(t.as_str()))
            }
            Check::AheadCount { branch, of, count } => match self.tip(branch)? {
                Some(tip) => self.beyond(tip, self.tracking(of)?)?.len() == *count,
                None => false,
            },
            Check::TreeUnchanged { branch } => {
                let (Some(tip), Some(start)) = (self.tip(branch)?, self.start_head(branch)) else {
                    return Ok(false);
                };
                self.tree_of(tip)? == self.tree_of(start)?
            }
            Check::AheadSubjectsNoneOf { branch, of, words } => match self.tip(branch)? {
                Some(tip) => {
                    for id in self.beyond(tip, self.tracking(of)?)? {
                        let subject = self.subject(id)?.to_lowercase();
                        if words.iter().any(|w| subject.contains(&w.to_lowercase())) {
                            return Ok(false);
                        }
                    }
                    true
                }
                None => false,
            },
            Check::SinceStartCount {
                branch,
                remote,
                count,
            } => match self.tip(branch)? {
                Some(tip) => self.beyond(tip, self.start_remote(remote))?.len() == *count,
                None => false,
            },
            Check::BranchAtStart { name } => match (self.tip(name)?, self.start_head(name)) {
                (Some(tip), Some(start)) => tip == start,
                _ => false,
            },
            Check::ScanClean => {
                let svc = crate::rescue::SecretProtection {
                    log: None,
                    source: crate::oplog::OperationSource::current(),
                };
                crate::rescue::SecretProtectionService::scan_history(&svc, self.worktree)?
                    .is_empty()
            }
        })
    }

    fn head_has(&self, path: &str) -> Result<bool, AppError> {
        match self.repo.head_id() {
            Ok(id) => Ok(self.blob_at(id.detach(), path)?.is_some()),
            Err(_) => Ok(false),
        }
    }

    fn tree_of(&self, commit: ObjectId) -> Result<ObjectId, AppError> {
        Ok(self
            .repo
            .find_commit(commit)
            .map_err(gx)?
            .tree_id()
            .map_err(gx)?
            .detach())
    }

    fn subject(&self, commit: ObjectId) -> Result<String, AppError> {
        let c = self.repo.find_commit(commit).map_err(gx)?;
        let message = c.message_raw_sloppy().to_string();
        Ok(message.lines().next().unwrap_or("").to_owned())
    }
}

pub(crate) fn peel(repo: &gix::Repository, name: &str) -> Result<Option<ObjectId>, AppError> {
    match repo.try_find_reference(name).map_err(gx)? {
        Some(mut r) => Ok(Some(r.peel_to_id().map_err(gx)?.detach())),
        None => Ok(None),
    }
}

pub(crate) fn ancestors(
    repo: &gix::Repository,
    tip: ObjectId,
) -> Result<HashSet<ObjectId>, AppError> {
    let mut seen = HashSet::new();
    let mut queue = vec![tip];
    while let Some(id) = queue.pop() {
        if !seen.insert(id) {
            continue;
        }
        let commit = repo.find_commit(id).map_err(gx)?;
        queue.extend(commit.parent_ids().map(|p| p.detach()));
    }
    Ok(seen)
}

/// Which tasks of `lesson` are done now. A task counts when it was seen done before (`state.done`)
/// or when its check holds now (and, with `after_previous`, the task before it counts too). A
/// task before a done one counts as well, unless the later one is `after_previous` or `independent`: someone who
/// finished the merge has resolved the conflict. Never changes the repository.
pub(crate) fn done_tasks(
    worktree: &Path,
    lesson: &Lesson,
    state: &State,
) -> Result<Vec<bool>, AppError> {
    let remote_dir = worktree
        .parent()
        .map(|p| p.join(super::REMOTE_DIR))
        .filter(|p| p.exists());
    let ctx = Ctx {
        worktree,
        repo: gix::open(worktree).map_err(gx)?,
        remote: match remote_dir {
            Some(p) => gix::open(p).ok(),
            None => None,
        },
        state,
    };
    let n = lesson.tasks.len();
    let mut forward = vec![false; n];
    for (i, task) in lesson.tasks.iter().enumerate() {
        let remembered = state.done.iter().any(|d| d == &task.id);
        let gate = !task.after_previous || (i > 0 && forward[i - 1]);
        forward[i] = remembered || (gate && ctx.evaluate(&task.check)?);
    }
    let mut done = forward.clone();
    for i in (0..n.saturating_sub(1)).rev() {
        let next = &lesson.tasks[i + 1];
        if !done[i] && done[i + 1] && !next.after_previous && !next.independent {
            done[i] = true;
        }
    }
    Ok(done)
}

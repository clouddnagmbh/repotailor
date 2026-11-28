// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The practice ground (wave 4, strand C; interface): a built-in learning repository with guided
//! tasks (branching, conflicts, rebase, rescue), safe and explained.
//!
//! The rules (docs/wellen/welle-4.md, decision 11):
//! - A practice repository is made under `<config>/practice/<lesson>-<unix>/` ([`PRACTICE_DIR`])
//!   with a local bare remote next to it (`remote.git`, [`REMOTE_DIR`]), built with the kit's
//!   write functions: no `git`, no network.
//! - The lessons are data compiled into the binary (`practice/lessons/<id>.json`, [`LESSONS`]).
//! - Progress lives in the repository itself (`.git/repotailor/practice.json`, [`STATE_FILE`],
//!   product principle 1). Whether a task is done is decided by the repository's state, not by
//!   the way there: solved with `git` on the command line counts as well.
//! - Starting opens the repository as a tab; resetting is an operation with undo; removing moves
//!   the folder to the trash.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::AppError;
use crate::RepoSet;
use crate::oplog::OperationResult;

/// Folder below the app's config folder that holds the practice repositories.
pub const PRACTICE_DIR: &str = "practice";
/// The bare remote inside each practice folder.
pub const REMOTE_DIR: &str = "remote.git";
/// The working tree inside each practice folder.
pub const WORKTREE_DIR: &str = "repository";
/// Progress, relative to the Git dir.
pub const STATE_FILE: &str = "repotailor/practice.json";
/// The format of [`STATE_FILE`] this build reads and writes.
pub const STATE_VERSION: u32 = 1;
/// The operation-log tag of a reset.
pub const ACTION_RESET: &str = "practice-reset";
/// The lessons of wave 4, in the order the app offers them.
pub const LESSONS: &[&str] = &[
    "first-commit",
    "branch-and-merge",
    "merge-conflict",
    "interactive-rebase",
    "undo-anything",
    "rescue-a-secret",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LessonLevel {
    Beginner,
    Intermediate,
    Advanced,
}

/// A lesson as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LessonInfo {
    /// One of [`LESSONS`].
    pub id: String,
    pub title: String,
    pub summary: String,
    pub level: LessonLevel,
    /// About how long it takes.
    pub minutes: u32,
    pub tasks: u32,
}

/// One task of a running lesson.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeTask {
    pub id: String,
    pub title: String,
    /// Markdown, plain words.
    pub instructions: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// The Git command line(s) that solve it ("How to do it on the command line").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub command: Vec<String>,
    pub done: bool,
}

/// A lesson in a practice repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeSession {
    pub lesson: String,
    pub title: String,
    /// Canonical path of the practice working tree (a tab id).
    pub worktree: String,
    /// Unix seconds.
    pub started: i64,
    pub tasks: Vec<PracticeTask>,
    /// Every task is done.
    pub finished: bool,
}

/// The answer of `practice_start`: the new session and the tabs with it open and active.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeStarted {
    pub session: PracticeSession,
    pub tabs: RepoSet,
}

/// What the app, the CLI and the MCP server call (strand C).
pub trait PracticeService: Send + Sync {
    fn lessons(&self) -> Result<Vec<LessonInfo>, AppError>;
    /// Builds a new practice repository for `lesson` under `config_dir` and returns its session
    /// (the caller opens the tab).
    fn start(&self, config_dir: &Path, lesson: &str) -> Result<PracticeSession, AppError>;
    /// The session of `worktree` with every task checked against the repository now; `None`
    /// for a repository that is not a practice repository.
    fn progress(&self, worktree: &Path) -> Result<Option<PracticeSession>, AppError>;
    /// Back to the lesson's start, as one operation.
    fn reset(&self, worktree: &Path) -> Result<OperationResult, AppError>;
    /// Moves the practice folder of `worktree` to the trash (only below `config_dir`).
    fn remove(&self, config_dir: &Path, worktree: &Path) -> Result<(), AppError>;
}

/// The ref that keeps the snapshot of the lesson's start (what a reset restores). Own namespace,
/// so the time machine's clean-up leaves it alone.
pub const START_REF: &str = "refs/repotailor/practice/start";

mod builder;
mod check;
mod lessons;
mod state;

/// Strand C's service.
#[derive(Debug, Clone, Copy, Default)]
pub struct Practice;

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

fn session(
    worktree: &Path,
    lesson: &lessons::Lesson,
    state: &state::State,
    done: &[bool],
) -> PracticeSession {
    let tasks: Vec<PracticeTask> = lesson
        .tasks
        .iter()
        .zip(done)
        .map(|(t, done)| PracticeTask {
            id: t.id.clone(),
            title: t.title.clone(),
            instructions: t.instructions.clone(),
            hint: t.hint.clone(),
            command: t.command.clone(),
            done: *done,
        })
        .collect();
    PracticeSession {
        lesson: lesson.id.clone(),
        title: lesson.title.clone(),
        worktree: worktree.display().to_string(),
        started: state.started,
        finished: tasks.iter().all(|t| t.done),
        tasks,
    }
}

impl PracticeService for Practice {
    fn lessons(&self) -> Result<Vec<LessonInfo>, AppError> {
        Ok(lessons::all()?
            .iter()
            .map(|l| LessonInfo {
                id: l.id.clone(),
                title: l.title.clone(),
                summary: l.summary.clone(),
                level: l.level,
                minutes: l.minutes,
                tasks: l.tasks.len() as u32,
            })
            .collect())
    }

    fn start(&self, config_dir: &Path, lesson: &str) -> Result<PracticeSession, AppError> {
        let lesson = lessons::get(lesson)?;
        let started = now();
        let built = builder::build(config_dir, lesson, started)?;
        let worktree = built.worktree;
        let result = (|| {
            // The snapshot a reset goes back to, under a ref the clean-up does not prune.
            let repo = crate::git::open(&worktree)?;
            let snapshot = crate::timemachine::write_snapshot(
                &repo,
                &worktree,
                crate::timemachine::SnapshotReason::Manual,
                None,
                started,
            )?;
            repo.set_own_ref(START_REF, Some(&snapshot.commit), None)?;
            let st = state::State {
                version: STATE_VERSION,
                lesson: lesson.id.clone(),
                started,
                done: Vec::new(),
                start: built.start,
            };
            state::write(&worktree, &st)?;
            let done = check::done_tasks(&worktree, lesson, &st)?;
            Ok(session(&worktree, lesson, &st, &done))
        })();
        if result.is_err()
            && let Some(folder) = worktree.parent()
        {
            let _ = std::fs::remove_dir_all(folder);
        }
        result
    }

    fn progress(&self, worktree: &Path) -> Result<Option<PracticeSession>, AppError> {
        let Some(mut st) = state::read(worktree)? else {
            return Ok(None);
        };
        let lesson = lessons::get(&st.lesson)?;
        let done = check::done_tasks(worktree, lesson, &st)?;
        // What was seen done stays done (a deleted branch that comes back, a commit that is
        // undone): remember it in the repository.
        let seen: Vec<String> = lesson
            .tasks
            .iter()
            .zip(&done)
            .filter(|(_, d)| **d)
            .map(|(t, _)| t.id.clone())
            .collect();
        if seen != st.done {
            st.done = seen;
            state::write(worktree, &st)?;
        }
        Ok(Some(session(worktree, lesson, &st, &done)))
    }

    fn reset(&self, worktree: &Path) -> Result<OperationResult, AppError> {
        let mut st = state::read(worktree)?
            .ok_or_else(|| AppError::not_found("this is not a practice repository"))?;
        let lesson = lessons::get(&st.lesson)?;
        let log = crate::undo::operation_log()
            .ok_or_else(|| AppError::invalid("the operation log is not available"))?;
        let start = crate::oplog::OperationStart {
            action: ACTION_RESET.into(),
            summary: format!("Reset the practice lesson \"{}\"", lesson.title),
            source: crate::oplog::OperationSource::current(),
            actor: crate::oplog::current_actor(),
            undoes: None,
        };
        let result =
            crate::timemachine::restore_operation(log.as_ref(), worktree, start, START_REF)?;
        // The practice remote is not part of the snapshot: put its branches back as well.
        if let Some(dir) = worktree
            .parent()
            .map(|p| p.join(REMOTE_DIR))
            .filter(|p| p.exists())
        {
            reset_remote(&dir, &st.start.remote)?;
        }
        st.done.clear();
        state::write(worktree, &st)?;
        Ok(result)
    }

    fn remove(&self, config_dir: &Path, worktree: &Path) -> Result<(), AppError> {
        let root = tk_git::canonical(&config_dir.join(PRACTICE_DIR))
            .map_err(|_| AppError::not_found("there are no practice repositories"))?;
        let work = tk_git::canonical(worktree)
            .map_err(|_| AppError::not_found(format!("{} does not exist", worktree.display())))?;
        let folder = work
            .strip_prefix(&root)
            .ok()
            .and_then(|rest| rest.components().next())
            .map(|first| root.join(first))
            .ok_or_else(|| {
                AppError::invalid("only repositories made by the practice ground can be removed")
            })?;
        let name = folder
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let trash = config_dir.join("trash").join(PRACTICE_DIR);
        std::fs::create_dir_all(&trash)?;
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or_default();
        std::fs::rename(&folder, trash.join(format!("{name}-{ms}")))?;
        Ok(())
    }
}

fn reset_remote(
    dir: &Path,
    start: &std::collections::BTreeMap<String, String>,
) -> Result<(), AppError> {
    let gx = |e: &dyn std::fmt::Display| AppError::Git {
        message: e.to_string(),
    };
    let remote = gix::open(dir).map_err(|e| gx(&e))?;
    let mut names = Vec::new();
    for r in remote
        .references()
        .map_err(|e| gx(&e))?
        .local_branches()
        .map_err(|e| gx(&e))?
    {
        names.push(r.map_err(|e| gx(&e))?.name().as_bstr().to_string());
    }
    for name in names {
        if !start.contains_key(&name) {
            remote
                .find_reference(name.as_str())
                .map_err(|e| gx(&e))?
                .delete()
                .map_err(|e| gx(&e))?;
        }
    }
    for (name, id) in start {
        let id = gix::ObjectId::from_hex(id.as_bytes()).map_err(|e| gx(&e))?;
        builder::set_ref(&remote, name, id)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn six_lessons_with_kebab_ids() {
        assert_eq!(super::LESSONS.len(), 6);
        for id in super::LESSONS {
            assert!(
                id.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
                "{id}"
            );
        }
        assert!(super::STATE_FILE.starts_with("repotailor/"), "principle 1");
    }
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! The practice ground (wave 4, strand C; interface): a built-in learning repository with guided
//! tasks (branching, conflicts, rebase, rescue), safe and explained.
//!
//! The rules (docs/wellen/welle-4.md, decision 11):
//! - A practice repository is made under `<config>/practice/<lesson>-<unix>/` ([`PRACTICE_DIR`])
//!   with a local bare remote next to it (`remote.git`, [`REMOTE_DIR`]), built with the kit's
//!   write functions: no `git`, no network.
//! - The lessons are data compiled into the binary (`practice/lessons/<id>.json`, [`LESSONS`]).
//! - Progress lives in the repository itself (`.git/gittailor/practice.json`, [`STATE_FILE`],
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
pub const STATE_FILE: &str = "gittailor/practice.json";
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

/// Strand C's service (interface stub).
#[derive(Debug, Clone, Copy, Default)]
pub struct Practice;

fn coming() -> AppError {
    AppError::coming(4, "C", "The practice ground")
}

impl PracticeService for Practice {
    fn lessons(&self) -> Result<Vec<LessonInfo>, AppError> {
        Err(coming())
    }

    fn start(&self, config_dir: &Path, lesson: &str) -> Result<PracticeSession, AppError> {
        let _ = (config_dir, lesson);
        Err(coming())
    }

    fn progress(&self, worktree: &Path) -> Result<Option<PracticeSession>, AppError> {
        let _ = worktree;
        Err(coming())
    }

    fn reset(&self, worktree: &Path) -> Result<OperationResult, AppError> {
        let _ = worktree;
        Err(coming())
    }

    fn remove(&self, config_dir: &Path, worktree: &Path) -> Result<(), AppError> {
        let _ = (config_dir, worktree);
        Err(coming())
    }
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
        assert!(super::STATE_FILE.starts_with("gittailor/"), "principle 1");
    }
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The lessons: data compiled into the binary (`lessons/<id>.json`).
//!
//! A lesson has a setup (steps that build the practice repository) and tasks. Each task has a
//! [`Check`] that looks at the state of the repository, never at the way it was reached.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

use super::LessonLevel;
use crate::AppError;

/// One step that builds the starting state.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub(crate) enum Step {
    /// A commit on `branch`. The checked-out branch (`main`) gets the files in its working tree;
    /// any other branch is created at `from` (default `main`) or extended without a checkout.
    Commit {
        branch: String,
        #[serde(default)]
        from: Option<String>,
        message: String,
        #[serde(default)]
        files: BTreeMap<String, String>,
        #[serde(default)]
        remove: Vec<String>,
    },
    /// Sends `branch` to the practice remote (and records `refs/remotes/origin/<branch>`).
    Publish { branch: String },
    /// An uncommitted file in the working tree.
    Write { path: String, content: String },
}

/// What a task looks at. See `check.rs` for each kind.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Check {
    All {
        checks: Vec<Check>,
    },
    Any {
        checks: Vec<Check>,
    },
    /// `path` is in the index or in `HEAD`.
    Tracked {
        path: String,
    },
    /// `path` is in the tree of the tip of `branch`.
    InBranch {
        branch: String,
        path: String,
    },
    /// The practice remote has `branch` at the same commit as the local branch.
    Published {
        branch: String,
    },
    BranchExists {
        name: String,
    },
    BranchMissing {
        name: String,
    },
    /// The start tip of `base` is an ancestor of `branch`, and `branch` has moved on.
    AheadOfStart {
        branch: String,
        base: String,
    },
    /// The tip of `branch` is an ancestor of `into` (both exist), and `branch` is not just where
    /// `into` started.
    Merged {
        branch: String,
        into: String,
    },
    MergeInProgress,
    /// No file of the index is in conflict.
    ConflictsResolved,
    /// A file of `HEAD` has every text of `contains` and none of `lacks`.
    HeadFile {
        path: String,
        #[serde(default)]
        contains: Vec<String>,
        #[serde(default)]
        lacks: Vec<String>,
    },
    /// `branch` has exactly `count` commits that `of` (a remote-tracking name like `origin/main`)
    /// does not have.
    AheadCount {
        branch: String,
        of: String,
        count: usize,
    },
    /// Every file is as at the start (same tree as the start tip of `branch`).
    TreeUnchanged {
        branch: String,
    },
    /// None of the commits `branch` has beyond `of` has a subject with one of `words`.
    AheadSubjectsNoneOf {
        branch: String,
        of: String,
        words: Vec<String>,
    },
    /// `branch` has exactly `count` commits that the start tip of the remote branch `remote` does
    /// not have.
    SinceStartCount {
        branch: String,
        remote: String,
        count: usize,
    },
    /// The branch points to the commit it had at the start.
    BranchAtStart {
        name: String,
    },
    /// No commit of the local history holds a secret the scanner finds.
    ScanClean,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct TaskData {
    pub id: String,
    pub title: String,
    pub instructions: String,
    #[serde(default)]
    pub hint: Option<String>,
    #[serde(default)]
    pub command: Vec<String>,
    /// Counts only after the task before it was seen done (for states that look the same
    /// before and after, like "the branch is back").
    #[serde(default)]
    pub after_previous: bool,
    /// Seeing it done says nothing about the tasks before it.
    #[serde(default)]
    pub independent: bool,
    pub check: Check,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Lesson {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub level: LessonLevel,
    pub minutes: u32,
    pub setup: Vec<Step>,
    pub tasks: Vec<TaskData>,
}

macro_rules! lesson_files {
    ($($id:literal),*) => { [$(include_str!(concat!("lessons/", $id, ".json"))),*] };
}

/// The lessons, in [`super::LESSONS`] order.
pub(crate) fn all() -> Result<&'static [Lesson], AppError> {
    static CACHE: OnceLock<Result<Vec<Lesson>, String>> = OnceLock::new();
    let loaded = CACHE.get_or_init(|| {
        let texts = lesson_files!(
            "first-commit",
            "branch-and-merge",
            "merge-conflict",
            "interactive-rebase",
            "undo-anything",
            "rescue-a-secret"
        );
        texts
            .iter()
            .map(|t| serde_json::from_str::<Lesson>(t).map_err(|e| e.to_string()))
            .collect()
    });
    match loaded {
        Ok(v) => Ok(v),
        Err(e) => Err(AppError::invalid(format!(
            "a built-in lesson is broken: {e}"
        ))),
    }
}

pub(crate) fn get(id: &str) -> Result<&'static Lesson, AppError> {
    all()?
        .iter()
        .find(|l| l.id == id)
        .ok_or_else(|| AppError::not_found(format!("there is no lesson called {id}")))
}

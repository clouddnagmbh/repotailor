// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Progress, stored in the repository itself (`.git/repotailor/practice.json`, principle 1).
//! A broken or newer file is an error and is never overwritten.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{STATE_FILE, STATE_VERSION};
use crate::AppError;

/// The refs at the start of the lesson (full names), for the checks and for the reset.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StartRefs {
    /// `refs/heads/*`.
    pub heads: BTreeMap<String, String>,
    /// The heads of the practice remote.
    pub remote: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct State {
    pub version: u32,
    pub lesson: String,
    /// Unix seconds.
    pub started: i64,
    /// Tasks seen done so far.
    #[serde(default)]
    pub done: Vec<String>,
    pub start: StartRefs,
}

pub(crate) fn path(worktree: &Path) -> PathBuf {
    worktree.join(".git").join(STATE_FILE)
}

pub(crate) fn read(worktree: &Path) -> Result<Option<State>, AppError> {
    let file = path(worktree);
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let state: State = serde_json::from_str(&text).map_err(|e| {
        AppError::invalid(format!(
            "{} is damaged ({e}); it was left as it is",
            file.display()
        ))
    })?;
    if state.version > STATE_VERSION {
        return Err(AppError::invalid(format!(
            "{} was written by a newer RepoTailor; it was left as it is",
            file.display()
        )));
    }
    Ok(Some(state))
}

pub(crate) fn write(worktree: &Path, state: &State) -> Result<(), AppError> {
    let file = path(worktree);
    let dir = file
        .parent()
        .ok_or_else(|| AppError::invalid("no folder for the practice progress"))?;
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".practice.json.{}", std::process::id()));
    let mut text = serde_json::to_string_pretty(state)
        .map_err(|e| AppError::invalid(format!("cannot write the progress: {e}")))?;
    text.push('\n');
    std::fs::write(&tmp, text)?;
    if let Err(e) = std::fs::rename(&tmp, &file) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

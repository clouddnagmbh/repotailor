// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 4, strand C: the practice ground (`rpt_app::practice::PracticeService`).
//! Interface stubs: every command answers `unsupported` ("wave 4, strand C") from `rpt-app` until
//! the strand fills the bodies; names, argument names and types stay. Practice repositories
//! live below the app's config folder (`Workspace::config_dir`).

use std::path::PathBuf;

use rpt_app::oplog::OperationResult;
use rpt_app::practice::{
    LessonInfo, Practice, PracticeService as _, PracticeSession, PracticeStarted,
};
use rpt_app::{AppError, RepoSet};
use tauri::State;

use crate::repos::Workspace;
use crate::tabs::Tabs;

#[tauri::command]
pub fn practice_lessons() -> Result<Vec<LessonInfo>, AppError> {
    Practice.lessons()
}

/// Builds the practice repository, then opens it as the active tab.
#[tauri::command]
pub fn practice_start(
    lesson: String,
    tabs: State<'_, Tabs>,
    workspace: State<'_, Workspace>,
) -> Result<PracticeStarted, AppError> {
    let session = Practice.start(workspace.config_dir(), &lesson)?;
    let tabs = tabs.open(&PathBuf::from(&session.worktree))?;
    Ok(PracticeStarted { session, tabs })
}

#[tauri::command]
pub fn practice_progress(tabs: State<'_, Tabs>) -> Result<Option<PracticeSession>, AppError> {
    Practice.progress(&tabs.active_path()?)
}

#[tauri::command]
pub fn practice_reset(tabs: State<'_, Tabs>) -> Result<OperationResult, AppError> {
    Practice.reset(&tabs.active_path()?)
}

/// Moves the practice folder of the tab `id` to the trash and closes the tab.
#[tauri::command]
pub fn practice_remove(
    id: String,
    tabs: State<'_, Tabs>,
    workspace: State<'_, Workspace>,
) -> Result<RepoSet, AppError> {
    Practice.remove(workspace.config_dir(), &PathBuf::from(&id))?;
    tabs.close(&id)
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, strand B: the index commands. Each acts on the active tab and runs on a blocking
//! thread (like the reads in `git.rs`); the work is `rpt_app::staging`. Undo classes are in
//! `rpt_app::undo::WRITE_COMMANDS`: stage/unstage are undone by the opposite command, a discard
//! keeps a backup ref and `git_restore_discard` brings the lines back.

use std::path::Path;

use rpt_app::AppError;
use rpt_app::git::types::index::{GitIndexDiff, GitPatch, GitPatchSide};
use rpt_app::staging;
use tauri::State;

use crate::tabs::Tabs;

async fn on_active<T: Send + 'static>(
    tabs: &Tabs,
    f: impl FnOnce(&Path) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let path = tabs.active_path()?;
    tauri::async_runtime::spawn_blocking(move || f(&path))
        .await
        .map_err(|e| AppError::Git {
            message: format!("Git failed: {e}"),
        })?
}

#[tauri::command]
pub async fn git_index_diff(
    path: String,
    side: GitPatchSide,
    tabs: State<'_, Tabs>,
) -> Result<GitIndexDiff, AppError> {
    on_active(&tabs, move |p| staging::index_diff(p, &path, side)).await
}

#[tauri::command]
pub async fn git_stage(paths: Vec<String>, tabs: State<'_, Tabs>) -> Result<(), AppError> {
    on_active(&tabs, move |p| staging::stage(p, &paths)).await
}

#[tauri::command]
pub async fn git_unstage(paths: Vec<String>, tabs: State<'_, Tabs>) -> Result<(), AppError> {
    on_active(&tabs, move |p| staging::unstage(p, &paths)).await
}

#[tauri::command]
pub async fn git_stage_patch(patch: GitPatch, tabs: State<'_, Tabs>) -> Result<(), AppError> {
    on_active(&tabs, move |p| staging::stage_patch(p, &patch)).await
}

#[tauri::command]
pub async fn git_unstage_patch(patch: GitPatch, tabs: State<'_, Tabs>) -> Result<(), AppError> {
    on_active(&tabs, move |p| staging::unstage_patch(p, &patch)).await
}

#[tauri::command]
pub async fn git_discard_patch(patch: GitPatch, tabs: State<'_, Tabs>) -> Result<(), AppError> {
    on_active(&tabs, move |p| staging::discard_patch(p, &patch)).await
}

/// Interface change (strand B): brings back the lines the last discard in `path` removed.
#[tauri::command]
pub async fn git_restore_discard(path: String, tabs: State<'_, Tabs>) -> Result<(), AppError> {
    on_active(&tabs, move |p| staging::restore_discard(p, &path)).await
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 1, strand C: the commands of this strand. Interface commit: every command is
//! registered and answers `unsupported`; the strand replaces the bodies (and keeps the names,
//! argument names and types: the TypeScript side calls them).

use gt_app::AppError;
use gt_app::RepoSet;
use gt_app::git::types::repos::GitRepoSummary;
use gt_app::workspace::{CloneRequest, SyncSettings, WorktreeInfo};

#[tauri::command]
pub async fn repos_summary(id: String) -> Result<GitRepoSummary, AppError> {
    let _ = &id;
    Err(AppError::not_yet("C", "repos_summary"))
}

#[tauri::command]
pub async fn repos_worktrees(id: String) -> Result<Vec<WorktreeInfo>, AppError> {
    let _ = &id;
    Err(AppError::not_yet("C", "repos_worktrees"))
}

#[tauri::command]
pub async fn repos_sync_settings() -> Result<SyncSettings, AppError> {
    Err(AppError::not_yet("C", "repos_sync_settings"))
}

#[tauri::command]
pub async fn repos_set_sync_settings(settings: SyncSettings) -> Result<SyncSettings, AppError> {
    let _ = &settings;
    Err(AppError::not_yet("C", "repos_set_sync_settings"))
}

#[tauri::command]
pub async fn repos_clone(request: CloneRequest) -> Result<RepoSet, AppError> {
    let _ = &request;
    Err(AppError::not_yet("C", "repos_clone"))
}

#[tauri::command]
pub async fn repos_init() -> Result<RepoSet, AppError> {
    Err(AppError::not_yet("C", "repos_init"))
}

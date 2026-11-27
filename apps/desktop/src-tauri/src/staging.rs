// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 1, strand B: the commands of this strand. Interface commit: every command is
//! registered and answers `unsupported`; the strand replaces the bodies (and keeps the names,
//! argument names and types: the TypeScript side calls them).

use gt_app::AppError;
use gt_app::git::types::index::{GitIndexDiff, GitPatch, GitPatchSide};

#[tauri::command]
pub async fn git_index_diff(path: String, side: GitPatchSide) -> Result<GitIndexDiff, AppError> {
    let _ = &path;
    let _ = &side;
    Err(AppError::not_yet("B", "git_index_diff"))
}

#[tauri::command]
pub async fn git_stage(paths: Vec<String>) -> Result<(), AppError> {
    let _ = &paths;
    Err(AppError::not_yet("B", "git_stage"))
}

#[tauri::command]
pub async fn git_unstage(paths: Vec<String>) -> Result<(), AppError> {
    let _ = &paths;
    Err(AppError::not_yet("B", "git_unstage"))
}

#[tauri::command]
pub async fn git_stage_patch(patch: GitPatch) -> Result<(), AppError> {
    let _ = &patch;
    Err(AppError::not_yet("B", "git_stage_patch"))
}

#[tauri::command]
pub async fn git_unstage_patch(patch: GitPatch) -> Result<(), AppError> {
    let _ = &patch;
    Err(AppError::not_yet("B", "git_unstage_patch"))
}

#[tauri::command]
pub async fn git_discard_patch(patch: GitPatch) -> Result<(), AppError> {
    let _ = &patch;
    Err(AppError::not_yet("B", "git_discard_patch"))
}

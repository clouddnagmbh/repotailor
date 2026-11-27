// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 1, strand F: the commands of this strand. Interface commit: every command is
//! registered and answers `unsupported`; the strand replaces the bodies (and keeps the names,
//! argument names and types: the TypeScript side calls them).

use gt_app::AppError;
use gt_app::git::types::actions::{GitAction, GitActionResult, GitPlan};
use gt_app::git::types::index::GitStagedCommit;
use gt_app::git::types::{GitCommit, GitConflict, GitIdentity, GitPullResult, GitResolution};

#[tauri::command]
pub async fn git_plan(action: GitAction) -> Result<GitPlan, AppError> {
    let _ = &action;
    Err(AppError::not_yet("F", "git_plan"))
}

#[tauri::command]
pub async fn git_apply(action: GitAction) -> Result<GitActionResult, AppError> {
    let _ = &action;
    Err(AppError::not_yet("F", "git_apply"))
}

#[tauri::command]
pub async fn git_undo(id: String) -> Result<GitActionResult, AppError> {
    let _ = &id;
    Err(AppError::not_yet("F", "git_undo"))
}

#[tauri::command]
pub async fn git_commit(message: String, paths: Vec<String>) -> Result<GitCommit, AppError> {
    let _ = &message;
    let _ = &paths;
    Err(AppError::not_yet("F", "git_commit"))
}

#[tauri::command]
pub async fn git_commit_staged(commit: GitStagedCommit) -> Result<GitCommit, AppError> {
    let _ = &commit;
    Err(AppError::not_yet("F", "git_commit_staged"))
}

#[tauri::command]
pub async fn git_checkout(branch: String) -> Result<(), AppError> {
    let _ = &branch;
    Err(AppError::not_yet("F", "git_checkout"))
}

#[tauri::command]
pub async fn git_create_branch(name: String, checkout: bool) -> Result<(), AppError> {
    let _ = &name;
    let _ = &checkout;
    Err(AppError::not_yet("F", "git_create_branch"))
}

#[tauri::command]
pub async fn git_push() -> Result<(), AppError> {
    Err(AppError::not_yet("F", "git_push"))
}

#[tauri::command]
pub async fn git_pull() -> Result<GitPullResult, AppError> {
    Err(AppError::not_yet("F", "git_pull"))
}

#[tauri::command]
pub async fn git_conflict(path: String) -> Result<GitConflict, AppError> {
    let _ = &path;
    Err(AppError::not_yet("F", "git_conflict"))
}

#[tauri::command]
pub async fn git_resolve(path: String, resolution: GitResolution) -> Result<(), AppError> {
    let _ = &path;
    let _ = &resolution;
    Err(AppError::not_yet("F", "git_resolve"))
}

#[tauri::command]
pub async fn git_resolve_text(path: String, text: String) -> Result<(), AppError> {
    let _ = &path;
    let _ = &text;
    Err(AppError::not_yet("F", "git_resolve_text"))
}

#[tauri::command]
pub async fn git_identity() -> Result<Option<GitIdentity>, AppError> {
    Err(AppError::not_yet("F", "git_identity"))
}

#[tauri::command]
pub async fn git_set_identity(identity: GitIdentity) -> Result<(), AppError> {
    let _ = &identity;
    Err(AppError::not_yet("F", "git_set_identity"))
}

#[tauri::command]
pub async fn git_has_credentials(host: String) -> Result<bool, AppError> {
    let _ = &host;
    Err(AppError::not_yet("F", "git_has_credentials"))
}

#[tauri::command]
pub async fn git_set_credentials(
    host: String,
    username: String,
    password: String,
) -> Result<(), AppError> {
    let _ = &host;
    let _ = &username;
    let _ = &password;
    Err(AppError::not_yet("F", "git_set_credentials"))
}

#[tauri::command]
pub async fn git_delete_credentials(host: String) -> Result<(), AppError> {
    let _ = &host;
    Err(AppError::not_yet("F", "git_delete_credentials"))
}

#[tauri::command]
pub async fn git_scan(paths: Vec<String>) -> Result<serde_json::Value, AppError> {
    let _ = &paths;
    Err(AppError::not_yet("F", "git_scan"))
}

#[tauri::command]
pub async fn git_config(key: String) -> Result<Option<String>, AppError> {
    let _ = &key;
    Err(AppError::not_yet("F", "git_config"))
}

#[tauri::command]
pub async fn review_repo() -> Result<serde_json::Value, AppError> {
    Err(AppError::not_yet("F", "review_repo"))
}

#[tauri::command]
pub async fn review_has_token(host: String) -> Result<bool, AppError> {
    let _ = &host;
    Err(AppError::not_yet("F", "review_has_token"))
}

#[tauri::command]
pub async fn review_set_token(host: String, token: String) -> Result<(), AppError> {
    let _ = &host;
    let _ = &token;
    Err(AppError::not_yet("F", "review_set_token"))
}

#[tauri::command]
pub async fn review_delete_token(host: String) -> Result<(), AppError> {
    let _ = &host;
    Err(AppError::not_yet("F", "review_delete_token"))
}

#[tauri::command]
pub async fn review_create(pull: serde_json::Value) -> Result<serde_json::Value, AppError> {
    let _ = &pull;
    Err(AppError::not_yet("F", "review_create"))
}

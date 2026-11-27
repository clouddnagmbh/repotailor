// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 1, strand A: the commands of this strand. Interface commit: every command is
//! registered and answers `unsupported`; the strand replaces the bodies (and keeps the names,
//! argument names and types: the TypeScript side calls them).

use gt_app::AppError;
use gt_app::ssh::{
    HostKeyDecision, HostKeyPrompt, KnownHost, SshAgentStatus, SshKey, SshKeyRequest,
};

#[tauri::command]
pub async fn ssh_keys() -> Result<Vec<SshKey>, AppError> {
    Err(AppError::not_yet("A", "ssh_keys"))
}

#[tauri::command]
pub async fn ssh_agent() -> Result<SshAgentStatus, AppError> {
    Err(AppError::not_yet("A", "ssh_agent"))
}

#[tauri::command]
pub async fn ssh_generate_key(request: SshKeyRequest) -> Result<SshKey, AppError> {
    let _ = &request;
    Err(AppError::not_yet("A", "ssh_generate_key"))
}

#[tauri::command]
pub async fn ssh_import_key(path: String) -> Result<SshKey, AppError> {
    let _ = &path;
    Err(AppError::not_yet("A", "ssh_import_key"))
}

#[tauri::command]
pub async fn ssh_delete_key(id: String) -> Result<(), AppError> {
    let _ = &id;
    Err(AppError::not_yet("A", "ssh_delete_key"))
}

#[tauri::command]
pub async fn ssh_restore_key(id: String) -> Result<SshKey, AppError> {
    let _ = &id;
    Err(AppError::not_yet("A", "ssh_restore_key"))
}

#[tauri::command]
pub async fn ssh_set_passphrase(id: String, passphrase: String) -> Result<(), AppError> {
    let _ = &id;
    let _ = &passphrase;
    Err(AppError::not_yet("A", "ssh_set_passphrase"))
}

#[tauri::command]
pub async fn ssh_forget_passphrase(id: String) -> Result<(), AppError> {
    let _ = &id;
    Err(AppError::not_yet("A", "ssh_forget_passphrase"))
}

#[tauri::command]
pub async fn ssh_known_hosts() -> Result<Vec<KnownHost>, AppError> {
    Err(AppError::not_yet("A", "ssh_known_hosts"))
}

#[tauri::command]
pub async fn ssh_remove_known_host(host: String) -> Result<(), AppError> {
    let _ = &host;
    Err(AppError::not_yet("A", "ssh_remove_known_host"))
}

#[tauri::command]
pub async fn ssh_pending_host_keys() -> Result<Vec<HostKeyPrompt>, AppError> {
    Err(AppError::not_yet("A", "ssh_pending_host_keys"))
}

#[tauri::command]
pub async fn ssh_answer_host_key(id: String, decision: HostKeyDecision) -> Result<(), AppError> {
    let _ = &id;
    let _ = &decision;
    Err(AppError::not_yet("A", "ssh_answer_host_key"))
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 4, strand E: the AI basics (`gt_app::ai::AiService`): settings and keys of this device,
//! the policy of the active repository, preview, run (events `ai://event`), cancel.
//! Interface stubs: every command answers `unsupported` ("wave 4, strand E") from `gt-app` until
//! the strand fills the bodies; names, argument names and types stay. [`setup`] (the state of the
//! running calls) is in `builder()` already and does nothing until the strand lands.

use gt_app::AppError;
use gt_app::ai::{
    Ai, AiPolicy, AiPreview, AiProviderKind, AiService as _, AiSettings, AiTask, AiTaskResult,
};
use tauri::{AppHandle, Runtime, State};

use crate::tabs::Tabs;

/// Strand E: manages the running calls (cancel by id) and emits `gt_app::ai::EVENT`.
pub fn setup<R: Runtime>(app: &AppHandle<R>) {
    let _ = app;
}

#[tauri::command]
pub fn ai_settings() -> Result<Option<AiSettings>, AppError> {
    Ai.settings()
}

#[tauri::command]
pub fn ai_set_settings(settings: Option<AiSettings>) -> Result<(), AppError> {
    Ai.set_settings(settings.as_ref())
}

#[tauri::command]
pub fn ai_has_key(provider: AiProviderKind) -> Result<bool, AppError> {
    Ai.has_key(provider)
}

#[tauri::command]
pub fn ai_delete_key(provider: AiProviderKind) -> Result<(), AppError> {
    Ai.delete_key(provider)
}

#[tauri::command]
pub fn ai_has_profile_key(profile: String) -> Result<bool, AppError> {
    Ai.has_profile_key(&profile)
}

#[tauri::command]
pub fn ai_set_profile_key(profile: String, key: String) -> Result<(), AppError> {
    Ai.set_profile_key(&profile, &key)
}

#[tauri::command]
pub fn ai_delete_profile_key(profile: String) -> Result<(), AppError> {
    Ai.delete_profile_key(&profile)
}

#[tauri::command]
pub fn ai_policy(tabs: State<'_, Tabs>) -> Result<AiPolicy, AppError> {
    Ai.policy(&tabs.active_path()?)
}

#[tauri::command]
pub fn ai_set_device_opt_out(off: bool, tabs: State<'_, Tabs>) -> Result<(), AppError> {
    Ai.set_device_opt_out(&tabs.active_path()?, off)
}

#[tauri::command]
pub fn ai_preview(task: AiTask, tabs: State<'_, Tabs>) -> Result<AiPreview, AppError> {
    Ai.preview(&tabs.active_path()?, &task)
}

#[tauri::command]
pub fn ai_confirm_preview(profile: String) -> Result<(), AppError> {
    Ai.confirm_preview(&profile)
}

/// Runs `task` under the caller's `id`; the events go out as `ai://event` (`AiTaskEvent`).
#[tauri::command]
pub fn ai_run(id: String, task: AiTask, tabs: State<'_, Tabs>) -> Result<AiTaskResult, AppError> {
    Ai.run(&tabs.active_path()?, &id, &task, &|_| {})
}

#[tauri::command]
pub fn ai_cancel(id: String) -> Result<(), AppError> {
    Ai.cancel(&id)
}

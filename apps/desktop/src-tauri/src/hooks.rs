// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 3, strand F: Git hooks with visible output, external diff and merge tools (`gt_app::hooks::HookService`).
//! Interface stubs: every command answers `unsupported` ("wave 3, strand F") until the strand
//! fills the bodies; names, argument names and types stay.

use gt_app::AppError;
use gt_app::hooks::{ExternalTool, HookEnvironment, HookInfo, HookRun, OpenTarget};
use gt_app::oplog::OperationResult;
use tauri::State;

use crate::tabs::Tabs;

/// The interface stub's answer, after the same check the real command makes first.
fn not_yet<T>(tabs: &Tabs) -> Result<T, AppError> {
    tabs.active_path()?;
    Err(AppError::coming(3, "F", "hooks and external tools"))
}

#[tauri::command]
pub fn hooks_environment(tabs: State<'_, Tabs>) -> Result<HookEnvironment, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn hooks_list(tabs: State<'_, Tabs>) -> Result<Vec<HookInfo>, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn hooks_runs(tabs: State<'_, Tabs>) -> Result<Vec<HookRun>, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn hooks_cancel(run: String, tabs: State<'_, Tabs>) -> Result<(), AppError> {
    let _ = run;
    not_yet(&tabs)
}

#[tauri::command]
pub fn hooks_skip_next(skip: bool, tabs: State<'_, Tabs>) -> Result<bool, AppError> {
    let _ = skip;
    not_yet(&tabs)
}

#[tauri::command]
pub fn tools_list(tabs: State<'_, Tabs>) -> Result<Vec<ExternalTool>, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn tools_diff(
    path: String,
    from: Option<String>,
    tool: Option<String>,
    tabs: State<'_, Tabs>,
) -> Result<(), AppError> {
    let _ = (path, from, tool);
    not_yet(&tabs)
}

#[tauri::command]
pub fn tools_merge(
    path: String,
    tool: Option<String>,
    tabs: State<'_, Tabs>,
) -> Result<OperationResult, AppError> {
    let _ = (path, tool);
    not_yet(&tabs)
}

#[tauri::command]
pub fn tools_open(
    target: OpenTarget,
    path: Option<String>,
    tabs: State<'_, Tabs>,
) -> Result<(), AppError> {
    let _ = (target, path);
    not_yet(&tabs)
}

/// Called once from `builder()`'s setup. Strand F fills it: the emitter of `hooks://output` (`gt_app::hooks::OUTPUT_EVENT`). Does nothing until then.
pub fn setup(app: &tauri::AppHandle) {
    let _ = app;
}

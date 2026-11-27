// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 3, strand G: WASM plugins: structure diff and mergers (`gt_app::plugins::PluginService`).
//! Interface stubs: every command answers `unsupported` ("wave 3, strand G") until the strand
//! fills the bodies; names, argument names and types stay.

use gt_app::AppError;
use gt_app::plugins::{DifferChoice, PluginInfo, StructureDiff, StructureDiffRequest};
use tauri::State;

use crate::tabs::Tabs;

/// The interface stub's answer, after the same check the real command makes first.
fn not_yet<T>(tabs: &Tabs) -> Result<T, AppError> {
    tabs.active_path()?;
    Err(AppError::coming(3, "G", "plugins and structure diff"))
}

/// The interface stub's answer for commands that need no repository.
fn coming<T>() -> Result<T, AppError> {
    Err(AppError::coming(3, "G", "plugins and structure diff"))
}

#[tauri::command]
pub fn plugins_list() -> Result<Vec<PluginInfo>, AppError> {
    coming()
}

#[tauri::command]
pub fn plugins_set_enabled(id: String, enabled: bool) -> Result<Vec<PluginInfo>, AppError> {
    let _ = (id, enabled);
    coming()
}

#[tauri::command]
pub fn plugins_install(path: Option<String>) -> Result<Vec<PluginInfo>, AppError> {
    let _ = path;
    coming()
}

#[tauri::command]
pub fn plugins_remove(id: String) -> Result<Vec<PluginInfo>, AppError> {
    let _ = id;
    coming()
}

#[tauri::command]
pub fn structure_differs(path: String) -> Result<Vec<DifferChoice>, AppError> {
    let _ = path;
    coming()
}

#[tauri::command]
pub fn structure_diff(
    request: StructureDiffRequest,
    tabs: State<'_, Tabs>,
) -> Result<StructureDiff, AppError> {
    let _ = request;
    not_yet(&tabs)
}

/// Called once from `builder()`'s setup. Strand G fills it: loads the plugin folder and calls `gt_app::plugins::install_merger`. Does nothing until then.
pub fn setup(app: &tauri::AppHandle) {
    let _ = app;
}

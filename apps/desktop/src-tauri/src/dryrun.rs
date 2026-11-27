// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 2, strand C: dry runs in memory (`gt_app::dryrun::DryRunService`), acting on the active
//! tab. Interface stubs: every command answers `unsupported` ("wave 2, strand C") until the strand
//! fills the bodies. Only `dryrun_accept` writes; running and discarding touch memory only.

use gt_app::AppError;
use gt_app::dryrun::DryRun;
use gt_app::git::types::GitDiff;
use gt_app::git::types::actions::GitAction;
use gt_app::oplog::OperationResult;
use tauri::State;

use crate::tabs::Tabs;

/// The interface stub's answer, after the same check the real command makes first.
fn not_yet<T>(tabs: &Tabs) -> Result<T, AppError> {
    tabs.active_path()?;
    Err(AppError::coming(2, "C", "dry runs"))
}

#[tauri::command]
pub fn dryrun_run(action: GitAction, tabs: State<'_, Tabs>) -> Result<DryRun, AppError> {
    let _ = action;
    not_yet(&tabs)
}

#[tauri::command]
pub fn dryrun_file_diff(
    id: String,
    path: String,
    tabs: State<'_, Tabs>,
) -> Result<GitDiff, AppError> {
    let _ = (id, path);
    not_yet(&tabs)
}

#[tauri::command]
pub fn dryrun_accept(id: String, tabs: State<'_, Tabs>) -> Result<OperationResult, AppError> {
    let _ = id;
    not_yet(&tabs)
}

#[tauri::command]
pub fn dryrun_discard(id: String, tabs: State<'_, Tabs>) -> Result<(), AppError> {
    let _ = id;
    not_yet(&tabs)
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 3, strand E: Git LFS (`gt_app::lfs::LfsService`).
//! Interface stubs: every command answers `unsupported` ("wave 3, strand E") until the strand
//! fills the bodies; names, argument names and types stay.

use gt_app::AppError;
use gt_app::lfs::{LfsProgress, LfsStatus};
use gt_app::oplog::OperationResult;
use tauri::State;

use crate::tabs::Tabs;

/// The interface stub's answer, after the same check the real command makes first.
fn not_yet<T>(tabs: &Tabs) -> Result<T, AppError> {
    tabs.active_path()?;
    Err(AppError::coming(3, "E", "Git LFS"))
}

#[tauri::command]
pub fn lfs_status(tabs: State<'_, Tabs>) -> Result<LfsStatus, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn lfs_pull(paths: Vec<String>, tabs: State<'_, Tabs>) -> Result<OperationResult, AppError> {
    let _ = paths;
    not_yet(&tabs)
}

#[tauri::command]
pub fn lfs_track(pattern: String, tabs: State<'_, Tabs>) -> Result<OperationResult, AppError> {
    let _ = pattern;
    not_yet(&tabs)
}

#[tauri::command]
pub fn lfs_untrack(pattern: String, tabs: State<'_, Tabs>) -> Result<OperationResult, AppError> {
    let _ = pattern;
    not_yet(&tabs)
}

#[tauri::command]
pub fn lfs_progress(tabs: State<'_, Tabs>) -> Result<Option<LfsProgress>, AppError> {
    not_yet(&tabs)
}

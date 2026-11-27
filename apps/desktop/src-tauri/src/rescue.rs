// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 2, strand F: the secret scan before a push and the rescue wizard
//! (`gt_app::rescue::SecretProtectionService`), acting on the active tab. Interface stubs: every
//! command answers `unsupported` ("wave 2, strand F") until the strand fills the bodies.

use gt_app::AppError;
use gt_app::dryrun::DryRun;
use gt_app::oplog::OperationResult;
use gt_app::rescue::{CommitFinding, OutgoingScan, RescueRequest};
use tauri::State;

use crate::tabs::Tabs;

/// The interface stub's answer, after the same check the real command makes first.
fn not_yet<T>(tabs: &Tabs) -> Result<T, AppError> {
    tabs.active_path()?;
    Err(AppError::coming(2, "F", "secret protection"))
}

#[tauri::command]
pub fn secrets_scan_outgoing(tabs: State<'_, Tabs>) -> Result<OutgoingScan, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn secrets_scan_history(tabs: State<'_, Tabs>) -> Result<Vec<CommitFinding>, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn secrets_rescue_plan(
    request: RescueRequest,
    tabs: State<'_, Tabs>,
) -> Result<DryRun, AppError> {
    let _ = request;
    not_yet(&tabs)
}

#[tauri::command]
pub fn secrets_rescue(
    request: RescueRequest,
    tabs: State<'_, Tabs>,
) -> Result<OperationResult, AppError> {
    let _ = request;
    not_yet(&tabs)
}

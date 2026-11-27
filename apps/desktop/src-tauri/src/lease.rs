// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 3, strand B: Force push with lease and protected branches (`gt_app::lease::ForcePushService`).
//! Interface stubs: every command answers `unsupported` ("wave 3, strand B") until the strand
//! fills the bodies; names, argument names and types stay.

use gt_app::AppError;
use gt_app::lease::{ForcePushPlan, ForcePushRequest, ProtectedBranches};
use gt_app::oplog::OperationResult;
use tauri::State;

use crate::tabs::Tabs;

/// The interface stub's answer, after the same check the real command makes first.
fn not_yet<T>(tabs: &Tabs) -> Result<T, AppError> {
    tabs.active_path()?;
    Err(AppError::coming(3, "B", "force push with lease"))
}

#[tauri::command]
pub fn lease_protected(tabs: State<'_, Tabs>) -> Result<ProtectedBranches, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn lease_set_protected(
    branches: ProtectedBranches,
    tabs: State<'_, Tabs>,
) -> Result<ProtectedBranches, AppError> {
    let _ = branches;
    not_yet(&tabs)
}

#[tauri::command]
pub fn lease_plan(
    request: ForcePushRequest,
    tabs: State<'_, Tabs>,
) -> Result<ForcePushPlan, AppError> {
    let _ = request;
    not_yet(&tabs)
}

#[tauri::command]
pub fn lease_push(
    request: ForcePushRequest,
    tabs: State<'_, Tabs>,
) -> Result<OperationResult, AppError> {
    let _ = request;
    not_yet(&tabs)
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 4, strand B: repository maintenance (`gt_app::maintenance::MaintenanceService`).
//! Interface stubs: every command answers `unsupported` ("wave 4, strand B") from `gt-app` until
//! the strand fills the bodies; names, argument names and types stay.

use gt_app::AppError;
use gt_app::dryrun::DryRun;
use gt_app::maintenance::{
    BranchReport, CleanupRequest, HealthReport, LargeFileQuery, LargeFiles, Maintenance,
    MaintenanceService as _,
};
use gt_app::oplog::OperationResult;
use tauri::State;

use crate::tabs::Tabs;

#[tauri::command]
pub fn maintenance_branches(
    stale_days: Option<u32>,
    tabs: State<'_, Tabs>,
) -> Result<BranchReport, AppError> {
    Maintenance.branches(&tabs.active_path()?, stale_days)
}

#[tauri::command]
pub fn maintenance_large_files(
    query: LargeFileQuery,
    tabs: State<'_, Tabs>,
) -> Result<LargeFiles, AppError> {
    Maintenance.large_files(&tabs.active_path()?, &query)
}

#[tauri::command]
pub fn maintenance_health(tabs: State<'_, Tabs>) -> Result<HealthReport, AppError> {
    Maintenance.health(&tabs.active_path()?)
}

#[tauri::command]
pub fn maintenance_cleanup_plan(
    request: CleanupRequest,
    tabs: State<'_, Tabs>,
) -> Result<DryRun, AppError> {
    Maintenance.cleanup_plan(&tabs.active_path()?, &request)
}

#[tauri::command]
pub fn maintenance_cleanup(
    request: CleanupRequest,
    tabs: State<'_, Tabs>,
) -> Result<OperationResult, AppError> {
    Maintenance.cleanup(&tabs.active_path()?, &request)
}

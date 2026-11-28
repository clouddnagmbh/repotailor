// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 4, strand B: repository maintenance (`rpt_app::maintenance`). Every command acts on the
//! active tab and runs on a blocking thread (the scans read objects). Only `maintenance_cleanup`
//! writes: it deletes local branches as one operation of the operation log with the same writer
//! as the other write commands, so the shared undo takes it back.

use std::path::Path;

use rpt_app::AppError;
use rpt_app::dryrun::DryRun;
use rpt_app::maintenance::{
    BranchReport, CleanupRequest, GitMaintenance, HealthReport, LargeFileQuery, LargeFiles,
    Maintenance, MaintenanceService as _,
};
use rpt_app::oplog::OperationResult;
use rpt_app::sync::Writer;
use tauri::{AppHandle, Runtime, State};

use crate::sync::write;
use crate::tabs::Tabs;

async fn read<T: Send + 'static>(
    tabs: &Tabs,
    f: impl FnOnce(&Path) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let path = tabs.active_path()?;
    tauri::async_runtime::spawn_blocking(move || f(&path))
        .await
        .map_err(|e| AppError::Git {
            message: format!("Git failed: {e}"),
        })?
}

#[tauri::command]
pub async fn maintenance_branches(
    stale_days: Option<u32>,
    tabs: State<'_, Tabs>,
) -> Result<BranchReport, AppError> {
    read(&tabs, move |p| Maintenance.branches(p, stale_days)).await
}

#[tauri::command]
pub async fn maintenance_large_files(
    query: LargeFileQuery,
    tabs: State<'_, Tabs>,
) -> Result<LargeFiles, AppError> {
    read(&tabs, move |p| Maintenance.large_files(p, &query)).await
}

#[tauri::command]
pub async fn maintenance_health(tabs: State<'_, Tabs>) -> Result<HealthReport, AppError> {
    read(&tabs, move |p| Maintenance.health(p)).await
}

#[tauri::command]
pub async fn maintenance_cleanup_plan(
    request: CleanupRequest,
    tabs: State<'_, Tabs>,
) -> Result<DryRun, AppError> {
    read(&tabs, move |p| Maintenance.cleanup_plan(p, &request)).await
}

#[tauri::command]
pub async fn maintenance_cleanup<R: Runtime>(
    request: CleanupRequest,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    write(&tabs, &app, move |w: &Writer<'_>, p| {
        GitMaintenance { writer: w }.cleanup(p, &request)
    })
    .await
}

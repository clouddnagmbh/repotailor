// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, strand B: force push with lease and protected branches (`rpt_app::lease`), on the
//! active tab. The plan reads only (what the last fetch brought, no network); the push is one
//! operation (snapshot before, backup ref of the overwritten remote tip, undo with a lease)
//! with the writer of the sync commands (profile, credentials from the keychain) and holds the
//! tab's activity guard like every write. The protected branches live in
//! `.git/repotailor/config` (`[protected]`).

use std::path::Path;

use rpt_app::AppError;
use rpt_app::lease::{self, ForcePushPlan, ForcePushRequest, ProtectedBranches};
use rpt_app::oplog::OperationResult;
use tauri::{AppHandle, Runtime, State};

use crate::sync::write;
use crate::tabs::Tabs;

async fn on_active<T: Send + 'static>(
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
pub async fn lease_protected(tabs: State<'_, Tabs>) -> Result<ProtectedBranches, AppError> {
    on_active(&tabs, lease::protected).await
}

#[tauri::command]
pub async fn lease_set_protected(
    branches: ProtectedBranches,
    tabs: State<'_, Tabs>,
) -> Result<ProtectedBranches, AppError> {
    on_active(&tabs, move |p| lease::set_protected(p, &branches)).await
}

#[tauri::command]
pub async fn lease_plan<R: Runtime>(
    request: ForcePushRequest,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<ForcePushPlan, AppError> {
    write(&tabs, &app, move |w, p| lease::plan(w, p, &request)).await
}

#[tauri::command]
pub async fn lease_push<R: Runtime>(
    request: ForcePushRequest,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    write(&tabs, &app, move |w, p| lease::push(w, p, &request)).await
}

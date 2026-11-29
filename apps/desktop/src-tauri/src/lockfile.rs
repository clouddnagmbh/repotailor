// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 7, strand E: regenerate a conflicted lockfile (`rpt_app::lockfile::LockfileService`).
//! Every command runs on a blocking thread; names, argument names and types are the interface's.
//! `lockfile_conflicted` and `lockfile_plan` only read (`READ_ONLY`); `lockfile_regenerate` is
//! the operation `lockfile-regenerate`, class `Log`.

use std::path::Path;

use rpt_app::AppError;
use rpt_app::lockfile::{
    LockfileOutput, LockfileService as _, Lockfiles, OUTPUT_EVENT, RegeneratePlan,
};
use rpt_app::oplog::OperationResult;
use tauri::{AppHandle, Emitter as _, Manager as _, Runtime, State};

use crate::repos::Workspace;
use crate::tabs::Tabs;

async fn blocking<T: Send + 'static>(
    path: std::path::PathBuf,
    busy: Option<rpt_app::workspace::ActivityGuard>,
    f: impl FnOnce(&Path) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let _busy = busy;
        f(&path)
    })
    .await
    .map_err(|e| AppError::Git {
        message: format!("Regenerating failed: {e}"),
    })?
}

/// The conflicted lockfiles of the active repository, each with its plan.
#[tauri::command]
pub async fn lockfile_conflicted(tabs: State<'_, Tabs>) -> Result<Vec<RegeneratePlan>, AppError> {
    blocking(tabs.active_path()?, None, |p| Lockfiles.conflicted(p)).await
}

#[tauri::command]
pub async fn lockfile_plan(
    path: String,
    tabs: State<'_, Tabs>,
) -> Result<RegeneratePlan, AppError> {
    blocking(tabs.active_path()?, None, move |p| Lockfiles.plan(p, &path)).await
}

/// Runs the plan the user confirmed, on a blocking thread (the package manager may take a
/// while); the background fetch rests on the repository meanwhile.
#[tauri::command]
pub async fn lockfile_regenerate<R: Runtime>(
    plan: RegeneratePlan,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    let wt = tabs.active_path()?;
    let busy = app
        .try_state::<Workspace>()
        .map(|ws| ws.activity().begin(&wt.to_string_lossy()));
    // The output goes out as the event `lockfile://output` while the command runs.
    let handle = app.clone();
    let path = plan.path.clone();
    let sink: rpt_app::lockfile::OutputSink = std::sync::Arc::new(move |data: &str| {
        let _ = handle.emit(
            OUTPUT_EVENT,
            LockfileOutput {
                path: path.clone(),
                data: data.to_owned(),
            },
        );
    });
    blocking(wt, busy, move |p| Lockfiles.regenerate_with(p, &plan, sink)).await
}

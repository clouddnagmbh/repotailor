// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 2, strand E: switching branches without a stash (`rpt_app::parking::GitParking`), acting on
//! the active tab on a blocking thread. The switch itself needs no command of its own beyond
//! `parking_switch`: `git_checkout` runs through the same seam (`Writer::apply`). Writes record
//! in the operation log installed with `rpt_app::parking::set_operation_log` (strand A's), and
//! hold the activity guard of the tab so the background work rests meanwhile.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rpt_app::AppError;
use rpt_app::oplog::OperationResult;
use rpt_app::parking::{GitParking, ParkedChanges, ParkingService, ParkingSettings, SwitchOutcome};
use rpt_app::profiles::{ProfileLookup, Profiles};
use rpt_app::sync::{self, Writer};
use tauri::{AppHandle, Manager as _, Runtime, State};

use crate::repos::Workspace;
use crate::tabs::Tabs;

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::Git {
        message: format!("Git failed: {e}"),
    }
}

fn config_dir<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    std::env::var_os("RPT_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| app.path().app_config_dir().ok())
}

/// Runs `f` with the parking service of the active working tree on a blocking thread.
async fn run<R: Runtime, T: Send + 'static>(
    tabs: &Tabs,
    app: &AppHandle<R>,
    f: impl FnOnce(&dyn ParkingService, &Path) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let path = tabs.active_path()?;
    let config = config_dir(app);
    let profiles = app.try_state::<Arc<Profiles>>().map(|p| Arc::clone(&p));
    let busy = app
        .try_state::<Workspace>()
        .map(|ws| ws.activity().begin(&path.to_string_lossy()));
    tauri::async_runtime::spawn_blocking(move || {
        let _busy = busy;
        let credentials = crate::sync::credentials();
        let writer = Writer {
            profiles: profiles.as_deref().map(|p| p as &dyn ProfileLookup),
            committed: None,
            signer: None,
            credentials: &credentials,
            identity: sync::app_identity(config.as_deref()),
            unsaved: false,
        };
        let log = rpt_app::parking::operation_log();
        let service = GitParking::new(&writer, log.as_ref());
        f(&service, &path)
    })
    .await
    .map_err(failed)?
}

#[tauri::command]
pub async fn parking_list<R: Runtime>(
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<Vec<ParkedChanges>, AppError> {
    run(&tabs, &app, |s, p| s.parked(p)).await
}

#[tauri::command]
pub async fn parking_switch<R: Runtime>(
    target: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<SwitchOutcome, AppError> {
    run(&tabs, &app, move |s, p| s.switch(p, &target)).await
}

#[tauri::command]
pub async fn parking_unpark<R: Runtime>(
    branch: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    run(&tabs, &app, move |s, p| s.unpark(p, &branch)).await
}

#[tauri::command]
pub async fn parking_drop<R: Runtime>(
    branch: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<Vec<ParkedChanges>, AppError> {
    run(&tabs, &app, move |s, p| s.drop_parked(p, &branch)).await
}

#[tauri::command]
pub async fn parking_settings<R: Runtime>(
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<ParkingSettings, AppError> {
    run(&tabs, &app, |s, p| s.settings(p)).await
}

#[tauri::command]
pub async fn parking_set_settings<R: Runtime>(
    settings: ParkingSettings,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<ParkingSettings, AppError> {
    run(&tabs, &app, move |s, p| s.set_settings(p, &settings)).await
}

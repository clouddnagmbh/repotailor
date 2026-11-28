// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 2, strand F: the secret scan before a push and the rescue wizard
//! (`rpt_app::rescue::SecretProtectionService`), acting on the active tab. Every command runs on a
//! blocking thread. Scanning and previewing only read. The rescue writes: it holds the activity
//! guard of the tab (the background fetch rests meanwhile) and is recorded in the operation log;
//! until strand A hands the app its log (`set_operation_log`) the rescue answers `unsupported`
//! rather than rewriting history without an undo (principle 3).

use std::path::Path;
use std::sync::OnceLock;

use rpt_app::AppError;
use rpt_app::dryrun::DryRun;
use rpt_app::oplog::{OperationLog, OperationResult, OperationSource};
use rpt_app::rescue::{
    CommitFinding, OutgoingScan, RescueRequest, SecretProtection, SecretProtectionService,
};
use tauri::{AppHandle, Manager as _, Runtime, State};

use crate::repos::Workspace;
use crate::tabs::Tabs;

static LOG: OnceLock<Box<dyn OperationLog>> = OnceLock::new();

/// Hands the rescue the app's operation log (strand A calls this once, before the first command).
pub fn set_operation_log(log: Box<dyn OperationLog>) {
    let _ = LOG.set(log);
}

fn service() -> SecretProtection<'static> {
    SecretProtection {
        log: LOG.get().map(|l| l.as_ref()),
        source: OperationSource::App,
    }
}

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::Git {
        message: format!("Git failed: {e}"),
    }
}

/// Runs `f` on the working tree of the active tab, on a blocking thread.
async fn on_active<T: Send + 'static>(
    tabs: &Tabs,
    busy: Option<rpt_app::workspace::ActivityGuard>,
    f: impl FnOnce(&Path) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let path = tabs.active_path()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _busy = busy;
        f(&path)
    })
    .await
    .map_err(failed)?
}

#[tauri::command]
pub async fn secrets_scan_outgoing(tabs: State<'_, Tabs>) -> Result<OutgoingScan, AppError> {
    on_active(&tabs, None, |p| service().scan_outgoing(p)).await
}

#[tauri::command]
pub async fn secrets_scan_history(tabs: State<'_, Tabs>) -> Result<Vec<CommitFinding>, AppError> {
    on_active(&tabs, None, |p| service().scan_history(p)).await
}

#[tauri::command]
pub async fn secrets_rescue_plan(
    request: RescueRequest,
    tabs: State<'_, Tabs>,
) -> Result<DryRun, AppError> {
    on_active(&tabs, None, move |p| service().rescue_plan(p, &request)).await
}

#[tauri::command]
pub async fn secrets_rescue<R: Runtime>(
    request: RescueRequest,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    let path = tabs.active_path()?;
    // The background fetch rests on this repository while history is rewritten.
    let busy = app
        .try_state::<Workspace>()
        .map(|ws| ws.activity().begin(&path.to_string_lossy()));
    on_active(&tabs, busy, move |p| service().rescue(p, &request)).await
}

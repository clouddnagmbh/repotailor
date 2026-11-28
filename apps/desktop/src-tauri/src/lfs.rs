// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, strand E: Git LFS (`rpt_app::lfs`) on the active tab, on blocking threads. [`setup`]
//! gives LFS transfers the stored HTTPS credentials of the keychain (the same as Git's); smudge
//! and clean themselves run inside every checkout and commit through the kit's content filter.

use std::path::Path;
use std::sync::Arc;

use rpt_app::AppError;
use rpt_app::git::types::GitError;
use rpt_app::lfs::{self, CredentialSource, Credentials, LfsProgress, LfsStatus};
use rpt_app::oplog::OperationResult;
use tauri::{AppHandle, Manager as _, Runtime, State};

use crate::repos::Workspace;
use crate::tabs::Tabs;

/// The keychain's HTTPS credentials, looked up per request.
struct Keychain;

impl CredentialSource for Keychain {
    fn get(&self, host: &str) -> Result<Option<Credentials>, GitError> {
        crate::sync::credentials().get(host)
    }
}

/// Called once from `builder()`'s setup.
pub fn setup<R: Runtime>(_app: &AppHandle<R>) {
    lfs::install_credentials(Arc::new(Keychain));
}

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::Git {
        message: format!("Git failed: {e}"),
    }
}

/// Runs `f` on the working tree of the active tab, on a blocking thread; with `app` (a write)
/// the background fetch and the timer rest on the repository meanwhile.
async fn on_active<R: Runtime, T: Send + 'static>(
    tabs: &Tabs,
    app: Option<&AppHandle<R>>,
    f: impl FnOnce(&Path) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let path = tabs.active_path()?;
    let busy = app
        .and_then(|a| a.try_state::<Workspace>())
        .map(|ws| ws.activity().begin(&path.to_string_lossy()));
    tauri::async_runtime::spawn_blocking(move || {
        let _busy = busy;
        f(&path)
    })
    .await
    .map_err(failed)?
}

#[tauri::command]
pub async fn lfs_status<R: Runtime>(
    _app: AppHandle<R>,
    tabs: State<'_, Tabs>,
) -> Result<LfsStatus, AppError> {
    on_active::<R, _>(&tabs, None, lfs::status).await
}

#[tauri::command]
pub async fn lfs_pull<R: Runtime>(
    app: AppHandle<R>,
    paths: Vec<String>,
    tabs: State<'_, Tabs>,
) -> Result<OperationResult, AppError> {
    on_active(&tabs, Some(&app), move |w| lfs::pull(w, &paths)).await
}

#[tauri::command]
pub async fn lfs_track<R: Runtime>(
    app: AppHandle<R>,
    pattern: String,
    tabs: State<'_, Tabs>,
) -> Result<OperationResult, AppError> {
    on_active(&tabs, Some(&app), move |w| lfs::track(w, &pattern)).await
}

#[tauri::command]
pub async fn lfs_untrack<R: Runtime>(
    app: AppHandle<R>,
    pattern: String,
    tabs: State<'_, Tabs>,
) -> Result<OperationResult, AppError> {
    on_active(&tabs, Some(&app), move |w| lfs::untrack(w, &pattern)).await
}

#[tauri::command]
pub async fn lfs_progress<R: Runtime>(
    _app: AppHandle<R>,
    tabs: State<'_, Tabs>,
) -> Result<Option<LfsProgress>, AppError> {
    on_active::<R, _>(&tabs, None, lfs::progress).await
}

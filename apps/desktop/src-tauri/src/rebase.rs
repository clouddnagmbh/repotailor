// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, strand A: interactive rebase, continue, skip, abort, pull with rebase
//! (`rpt_app::rebase`), acting on the active tab. Every command that writes runs through the
//! app's `Writer` (profile, identity, signing) as one operation, holding the activity guard;
//! `rebase_preview` is a dry run kept for `dryrun_accept`; `rebase_todo` and `rebase_progress`
//! read only.

use rpt_app::AppError;
use rpt_app::dryrun::DryRun;
use rpt_app::git::types::actions::GitAction;
use rpt_app::oplog::OperationResult;
use rpt_app::rebase::{self, RebaseOutcome, RebaseProgress, RebaseRequest, RebaseTodo};
use tauri::{AppHandle, Runtime, State};

use crate::sync::write;
use crate::tabs::Tabs;

#[tauri::command]
pub async fn rebase_todo<R: Runtime>(
    request: RebaseRequest,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<RebaseTodo, AppError> {
    write(&tabs, &app, move |w, p| rebase::todo(w, p, &request)).await
}

#[tauri::command]
pub async fn rebase_preview<R: Runtime>(
    request: RebaseRequest,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<DryRun, AppError> {
    crate::dryrun::with_service(&tabs, &app, false, move |s, p| s.run(p, &request.action())).await
}

#[tauri::command]
pub async fn rebase_progress(tabs: State<'_, Tabs>) -> Result<Option<RebaseProgress>, AppError> {
    let path = tabs.active_path()?;
    tauri::async_runtime::spawn_blocking(move || rebase::progress(&path))
        .await
        .map_err(|e| AppError::Git {
            message: format!("Git failed: {e}"),
        })?
}

#[tauri::command]
pub async fn rebase_start<R: Runtime>(
    request: RebaseRequest,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<RebaseOutcome, AppError> {
    write(&tabs, &app, move |w, p| {
        rebase::run(w, p, &request.action())
    })
    .await
}

#[tauri::command]
pub async fn rebase_continue<R: Runtime>(
    message: Option<String>,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<RebaseOutcome, AppError> {
    write(&tabs, &app, move |w, p| {
        rebase::run(w, p, &GitAction::RebaseContinue { message })
    })
    .await
}

#[tauri::command]
pub async fn rebase_skip<R: Runtime>(
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<RebaseOutcome, AppError> {
    write(&tabs, &app, |w, p| {
        rebase::run(w, p, &GitAction::RebaseSkip)
    })
    .await
}

#[tauri::command]
pub async fn rebase_abort<R: Runtime>(
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    write(&tabs, &app, |w, p| {
        if rebase::progress(p)?.is_none() {
            return Err(AppError::invalid("No rebase is in progress."));
        }
        Ok(rebase::run(w, p, &GitAction::Abort)?.result)
    })
    .await
}

#[tauri::command]
pub async fn rebase_pull<R: Runtime>(
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<RebaseOutcome, AppError> {
    write(&tabs, &app, |w, p| {
        rebase::run(w, p, &GitAction::PullRebase)
    })
    .await
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, strand F: Git hooks with visible output, external diff and merge tools (`rpt_app::hooks::HookService`).
//! Every command acts on the active tab and runs on a blocking thread. Hook output is sent live
//! as the event `hooks://output` (`rpt_app::hooks::OUTPUT_EVENT`); the merge tool is a write
//! (an operation, the background fetch rests meanwhile).

use std::path::Path;

use rpt_app::AppError;
use rpt_app::hooks::{
    ExternalTool, HookEnvironment, HookInfo, HookRun, HookService, Hooks, OUTPUT_EVENT, OpenTarget,
};
use rpt_app::oplog::OperationResult;
use tauri::{AppHandle, Emitter as _, Manager as _, Runtime, State};

use crate::repos::Workspace;
use crate::tabs::Tabs;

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
    .map_err(|e| AppError::Git {
        message: format!("Git failed: {e}"),
    })?
}

#[tauri::command]
pub async fn hooks_environment(tabs: State<'_, Tabs>) -> Result<HookEnvironment, AppError> {
    on_active(&tabs, None, |p| Hooks.environment(p)).await
}

#[tauri::command]
pub async fn hooks_list(tabs: State<'_, Tabs>) -> Result<Vec<HookInfo>, AppError> {
    on_active(&tabs, None, |p| Hooks.list(p)).await
}

#[tauri::command]
pub async fn hooks_runs(tabs: State<'_, Tabs>) -> Result<Vec<HookRun>, AppError> {
    on_active(&tabs, None, |p| Hooks.runs(p)).await
}

#[tauri::command]
pub async fn hooks_cancel(run: String, tabs: State<'_, Tabs>) -> Result<(), AppError> {
    on_active(&tabs, None, move |p| Hooks.cancel(p, &run)).await
}

#[tauri::command]
pub async fn hooks_skip_next(skip: bool, tabs: State<'_, Tabs>) -> Result<bool, AppError> {
    on_active(&tabs, None, move |p| Hooks.skip_next(p, skip)).await
}

#[tauri::command]
pub async fn tools_list(tabs: State<'_, Tabs>) -> Result<Vec<ExternalTool>, AppError> {
    on_active(&tabs, None, |p| Hooks.tools(p)).await
}

#[tauri::command]
pub async fn tools_diff(
    path: String,
    from: Option<String>,
    tool: Option<String>,
    tabs: State<'_, Tabs>,
) -> Result<(), AppError> {
    on_active(&tabs, None, move |p| {
        Hooks.diff(p, &path, from.as_deref(), tool.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn tools_merge<R: Runtime>(
    path: String,
    tool: Option<String>,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    let wt = tabs.active_path()?;
    let busy = app
        .try_state::<Workspace>()
        .map(|ws| ws.activity().begin(&wt.to_string_lossy()));
    on_active(&tabs, busy, move |p| Hooks.merge(p, &path, tool.as_deref())).await
}

#[tauri::command]
pub async fn tools_open(
    target: OpenTarget,
    path: Option<String>,
    tabs: State<'_, Tabs>,
) -> Result<(), AppError> {
    on_active(&tabs, None, move |p| Hooks.open(p, target, path.as_deref())).await
}

/// Called once from `builder()`'s setup: hook output lines go out as the event `hooks://output`.
pub fn setup(app: &tauri::AppHandle) {
    let handle = app.clone();
    rpt_app::hooks::set_output_sink(move |line| {
        let _ = handle.emit(OUTPUT_EVENT, line);
    });
}

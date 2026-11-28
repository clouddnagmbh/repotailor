// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 2, strand A: the time machine (operation log, snapshots, timeline, restore, recovery) on
//! `rpt_app::{oplog, timemachine}`, acting on the active tab, on blocking threads. [`setup`]
//! hands the process-wide operation log to the services that record operations (the secret
//! rescue) and starts the snapshot timer: every open tab whose time machine is on gets a
//! snapshot when its interval is over and something changed; once an hour old points are
//! removed (retention). The timer rests on a repository while an action runs there.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use rpt_app::AppError;
use rpt_app::dryrun::DryRun;
use rpt_app::git::types::GitDiff;
use rpt_app::oplog::{OperationLog, OperationResult, Recovery, RecoveryChoice};
use rpt_app::timemachine::{
    self, GitTimeMachine, RestorePoint, Snapshot, TimeMachineService, TimeMachineSettings,
    TimelinePage, TimelineQuery,
};
use tauri::{AppHandle, Manager as _, Runtime, State};

use crate::repos::Workspace;
use crate::tabs::Tabs;

/// How often the timer looks whether a tab is due (the interval itself is at least a minute).
const TIMER_EVERY: Duration = Duration::from_secs(30);
/// How often retention runs per repository.
const PRUNE_EVERY: Duration = Duration::from_secs(3600);

fn service() -> GitTimeMachine {
    GitTimeMachine::new(timemachine::operation_log())
}

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::Git {
        message: format!("Git failed: {e}"),
    }
}

/// Runs `f` on the working tree of the active tab, on a blocking thread; with `app` (an action
/// that writes) the background fetch and the timer rest on the repository meanwhile.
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

async fn read_active<T: Send + 'static>(
    tabs: &Tabs,
    f: impl FnOnce(&Path) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    on_active::<tauri::Wry, T>(tabs, None, f).await
}

#[tauri::command]
pub async fn tm_timeline(
    query: TimelineQuery,
    tabs: State<'_, Tabs>,
) -> Result<TimelinePage, AppError> {
    read_active(&tabs, move |p| service().timeline(p, &query)).await
}

#[tauri::command]
pub async fn tm_snapshot<R: Runtime>(
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<Snapshot, AppError> {
    on_active(&tabs, Some(&app), |p| service().snapshot(p)).await
}

#[tauri::command]
pub async fn tm_restore_plan(
    point: RestorePoint,
    tabs: State<'_, Tabs>,
) -> Result<DryRun, AppError> {
    read_active(&tabs, move |p| service().restore_plan(p, &point)).await
}

#[tauri::command]
pub async fn tm_restore<R: Runtime>(
    point: RestorePoint,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    on_active(&tabs, Some(&app), move |p| service().restore(p, &point)).await
}

#[tauri::command]
pub async fn tm_settings(tabs: State<'_, Tabs>) -> Result<TimeMachineSettings, AppError> {
    read_active(&tabs, |p| service().settings(p)).await
}

#[tauri::command]
pub async fn tm_set_settings(
    settings: TimeMachineSettings,
    tabs: State<'_, Tabs>,
) -> Result<TimeMachineSettings, AppError> {
    read_active(&tabs, move |p| service().set_settings(p, &settings)).await
}

#[tauri::command]
pub async fn tm_recovery(tabs: State<'_, Tabs>) -> Result<Option<Recovery>, AppError> {
    read_active(&tabs, |p| service().recovery(p)).await
}

#[tauri::command]
pub async fn tm_resolve_recovery<R: Runtime>(
    choice: RecoveryChoice,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<Option<OperationResult>, AppError> {
    on_active(&tabs, Some(&app), move |p| {
        service().resolve_recovery(p, choice)
    })
    .await
}

#[tauri::command]
pub async fn tm_file_diff(
    point: RestorePoint,
    path: String,
    tabs: State<'_, Tabs>,
) -> Result<GitDiff, AppError> {
    read_active(&tabs, move |p| service().file_diff(p, &point, &path)).await
}

/// Hands the one process-wide operation log to every service that records operations: the
/// dry run (Tauri managed state, strand C), every write and undo (strand B), parking (strand E)
/// and the secret rescue (strand F).
pub fn install_operation_log<R: Runtime>(app: &AppHandle<R>) {
    let log = timemachine::operation_log();
    app.manage(log.clone() as Arc<dyn OperationLog>);
    rpt_app::undo::install_operation_log(log.clone());
    crate::rescue::set_operation_log(Box::new(log.clone()));
    rpt_app::parking::set_operation_log(Some(log));
}

/// Called once from `builder()`'s setup: installs the operation log
/// ([`install_operation_log`]) and starts the snapshot timer (off while measuring budgets).
pub fn setup<R: Runtime>(app: &AppHandle<R>) {
    install_operation_log(app);
    if std::env::var_os("RPT_PERF_DIR").is_some() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let mut pruned: std::collections::HashMap<String, std::time::Instant> = Default::default();
        loop {
            std::thread::sleep(TIMER_EVERY);
            let Some(tabs) = app.try_state::<Tabs>() else {
                continue;
            };
            let workspace = app.try_state::<Workspace>();
            for tab in tabs.list().tabs {
                if workspace
                    .as_ref()
                    .is_some_and(|ws| ws.activity().is_busy(&tab.id))
                {
                    continue;
                }
                let path = Path::new(&tab.id);
                // Failures are quiet: the timer tries again on its next pass.
                let _ = timemachine::timer_snapshot(path, timemachine::unix_now());
                if pruned
                    .get(&tab.id)
                    .is_none_or(|t| t.elapsed() >= PRUNE_EVERY)
                {
                    if let Ok(s) = timemachine::load_settings(path) {
                        let _ = timemachine::prune(path, s.keep_days, timemachine::unix_now());
                    }
                    pruned.insert(tab.id.clone(), std::time::Instant::now());
                }
            }
        }
    });
}

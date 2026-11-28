// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 4, strand A: paste a Git command (`rpt_app::gitcmd`), acting on the active tab. Parsing
//! and planning read only (a rewriting step is planned as a dry run kept for the preview);
//! `gitcmd_run` runs the step through the app's `Writer` (profile, identity, signing,
//! credentials) as one operation, holding the activity guard.

use rpt_app::AppError;
use rpt_app::git::types::actions::GitAction;
use rpt_app::gitcmd::{self, CommandParse, CommandPlan, CommandStep};
use rpt_app::oplog::OperationResult;
use tauri::{AppHandle, Runtime, State};

use crate::sync::write;
use crate::tabs::Tabs;

/// Parsing works without a tab too (relative paths and revisions then stay unresolved).
#[tauri::command]
pub async fn gitcmd_parse(text: String, tabs: State<'_, Tabs>) -> Result<CommandParse, AppError> {
    let path = tabs.active_path().ok();
    tauri::async_runtime::spawn_blocking(move || gitcmd::parse(path.as_deref(), &text))
        .await
        .map_err(|e| AppError::Git {
            message: format!("Git failed: {e}"),
        })?
}

#[tauri::command]
pub async fn gitcmd_plan<R: Runtime>(
    step: CommandStep,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<CommandPlan, AppError> {
    if gitcmd::needs_dry_run(&step) {
        return crate::dryrun::with_service(&tabs, &app, false, move |s, p| {
            gitcmd::plan_dry(s, p, &step)
        })
        .await;
    }
    write(&tabs, &app, move |w, p| gitcmd::plan(w, None, p, &step)).await
}

#[tauri::command]
pub async fn gitcmd_run<R: Runtime>(
    step: CommandStep,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    write(&tabs, &app, move |w, p| gitcmd::run(w, p, &step)).await
}

#[tauri::command]
pub fn gitcmd_command_for(action: GitAction) -> Vec<String> {
    gitcmd::command_for(&action)
}

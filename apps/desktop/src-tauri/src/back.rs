// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 8, "Back": the previous branch of the active repository and the switch to it
//! (`rpt_app::back`). `git_previous_branch` only reads (`READ_ONLY`); `git_switch_back` is the
//! normal switch through the `Writer`, so parking, hooks, protected branches and undo apply
//! (class `Journal`, like `git_checkout`).

use rpt_app::AppError;
use rpt_app::back::PreviousBranch;
use tauri::{AppHandle, Runtime, State};

use crate::sync::write;
use crate::tabs::Tabs;

#[tauri::command]
pub async fn git_previous_branch(
    tabs: State<'_, Tabs>,
) -> Result<Option<PreviousBranch>, AppError> {
    let path = tabs.active_path()?;
    tauri::async_runtime::spawn_blocking(move || rpt_app::back::previous(&path))
        .await
        .map_err(|e| AppError::Git {
            message: format!("Git failed: {e}"),
        })?
}

#[tauri::command]
pub async fn git_switch_back<R: Runtime>(
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<(), AppError> {
    write(&tabs, &app, move |w, p| {
        rpt_app::back::switch_back(w, p).map(|_| ())
    })
    .await
}

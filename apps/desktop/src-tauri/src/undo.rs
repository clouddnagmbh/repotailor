// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 2, strand B: undo and redo of every operation through the operation log
//! (`gt_app::undo`), acting on the active tab. Undo and redo are operations themselves (with a
//! snapshot before them); a stale one is refused in plain words and changes nothing. Without an
//! installed operation log (`gt_app::undo::install_operation_log`, strand A's) the state is
//! empty and undo answers `unsupported`.

use gt_app::AppError;
use gt_app::oplog::OperationResult;
use gt_app::undo::UndoState;
use tauri::{AppHandle, Runtime, State};

use crate::sync::write;
use crate::tabs::Tabs;

#[tauri::command]
pub async fn undo_state(tabs: State<'_, Tabs>) -> Result<UndoState, AppError> {
    let path = tabs.active_path()?;
    tauri::async_runtime::spawn_blocking(move || gt_app::undo::state(&path))
        .await
        .map_err(|e| AppError::Git {
            message: format!("Git failed: {e}"),
        })?
}

#[tauri::command]
pub async fn undo_undo<R: Runtime>(
    id: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    write(&tabs, &app, move |w, p| w.undo_operation(p, &id)).await
}

#[tauri::command]
pub async fn undo_redo<R: Runtime>(
    id: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    write(&tabs, &app, move |w, p| w.redo_operation(p, &id)).await
}

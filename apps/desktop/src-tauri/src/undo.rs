// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 2, strand B: undo and redo of every operation through the operation log
//! (`gt_app::undo::UndoService`), acting on the active tab. Interface stubs: every command answers
//! `unsupported` ("wave 2, strand B") until the strand fills the bodies.

use gt_app::AppError;
use gt_app::oplog::OperationResult;
use gt_app::undo::UndoState;
use tauri::State;

use crate::tabs::Tabs;

/// The interface stub's answer, after the same check the real command makes first.
fn not_yet<T>(tabs: &Tabs) -> Result<T, AppError> {
    tabs.active_path()?;
    Err(AppError::coming(2, "B", "undo for every operation"))
}

#[tauri::command]
pub fn undo_state(tabs: State<'_, Tabs>) -> Result<UndoState, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn undo_undo(id: String, tabs: State<'_, Tabs>) -> Result<OperationResult, AppError> {
    let _ = id;
    not_yet(&tabs)
}

#[tauri::command]
pub fn undo_redo(id: String, tabs: State<'_, Tabs>) -> Result<OperationResult, AppError> {
    let _ = id;
    not_yet(&tabs)
}

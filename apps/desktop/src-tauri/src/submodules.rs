// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 3, strand D: Submodules, sparse checkout, linked worktrees (`gt_app::submodules::SubmoduleService`).
//! Interface stubs: every command answers `unsupported` ("wave 3, strand D") until the strand
//! fills the bodies; names, argument names and types stay.

use gt_app::AppError;
use gt_app::oplog::OperationResult;
use gt_app::submodules::{
    SparseCheckout, SubmoduleAdd, SubmoduleInfo, SubmoduleUpdate, WorktreeAdd,
};
use gt_app::workspace::WorktreeInfo;
use tauri::State;

use crate::tabs::Tabs;

/// The interface stub's answer, after the same check the real command makes first.
fn not_yet<T>(tabs: &Tabs) -> Result<T, AppError> {
    tabs.active_path()?;
    Err(AppError::coming(
        3,
        "D",
        "submodules, sparse checkout and worktrees",
    ))
}

#[tauri::command]
pub fn submodules_list(tabs: State<'_, Tabs>) -> Result<Vec<SubmoduleInfo>, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn submodules_update(
    update: SubmoduleUpdate,
    tabs: State<'_, Tabs>,
) -> Result<OperationResult, AppError> {
    let _ = update;
    not_yet(&tabs)
}

#[tauri::command]
pub fn submodules_add(
    add: SubmoduleAdd,
    tabs: State<'_, Tabs>,
) -> Result<OperationResult, AppError> {
    let _ = add;
    not_yet(&tabs)
}

#[tauri::command]
pub fn submodules_remove(path: String, tabs: State<'_, Tabs>) -> Result<OperationResult, AppError> {
    let _ = path;
    not_yet(&tabs)
}

#[tauri::command]
pub fn sparse_get(tabs: State<'_, Tabs>) -> Result<SparseCheckout, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn sparse_set(
    sparse: SparseCheckout,
    tabs: State<'_, Tabs>,
) -> Result<OperationResult, AppError> {
    let _ = sparse;
    not_yet(&tabs)
}

#[tauri::command]
pub fn worktrees_add(add: WorktreeAdd, tabs: State<'_, Tabs>) -> Result<WorktreeInfo, AppError> {
    let _ = add;
    not_yet(&tabs)
}

#[tauri::command]
pub fn worktrees_remove(
    name: String,
    force: bool,
    tabs: State<'_, Tabs>,
) -> Result<Vec<WorktreeInfo>, AppError> {
    let _ = (name, force);
    not_yet(&tabs)
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 3, strand A: Interactive rebase, continue, skip, abort, pull with rebase (`gt_app::rebase::RebaseService`).
//! Interface stubs: every command answers `unsupported` ("wave 3, strand A") until the strand
//! fills the bodies; names, argument names and types stay.

use gt_app::AppError;
use gt_app::dryrun::DryRun;
use gt_app::oplog::OperationResult;
use gt_app::rebase::{RebaseOutcome, RebaseProgress, RebaseRequest, RebaseTodo};
use tauri::State;

use crate::tabs::Tabs;

/// The interface stub's answer, after the same check the real command makes first.
fn not_yet<T>(tabs: &Tabs) -> Result<T, AppError> {
    tabs.active_path()?;
    Err(AppError::coming(3, "A", "rebase"))
}

#[tauri::command]
pub fn rebase_todo(request: RebaseRequest, tabs: State<'_, Tabs>) -> Result<RebaseTodo, AppError> {
    let _ = request;
    not_yet(&tabs)
}

#[tauri::command]
pub fn rebase_preview(request: RebaseRequest, tabs: State<'_, Tabs>) -> Result<DryRun, AppError> {
    let _ = request;
    not_yet(&tabs)
}

#[tauri::command]
pub fn rebase_progress(tabs: State<'_, Tabs>) -> Result<Option<RebaseProgress>, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn rebase_start(
    request: RebaseRequest,
    tabs: State<'_, Tabs>,
) -> Result<RebaseOutcome, AppError> {
    let _ = request;
    not_yet(&tabs)
}

#[tauri::command]
pub fn rebase_continue(
    message: Option<String>,
    tabs: State<'_, Tabs>,
) -> Result<RebaseOutcome, AppError> {
    let _ = message;
    not_yet(&tabs)
}

#[tauri::command]
pub fn rebase_skip(tabs: State<'_, Tabs>) -> Result<RebaseOutcome, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn rebase_abort(tabs: State<'_, Tabs>) -> Result<OperationResult, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn rebase_pull(tabs: State<'_, Tabs>) -> Result<RebaseOutcome, AppError> {
    not_yet(&tabs)
}

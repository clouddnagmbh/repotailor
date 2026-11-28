// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 7, strand E: regenerate a conflicted lockfile (`gt_app::lockfile::LockfileService`).
//! Interface stubs: `lockfile_plan` and `lockfile_regenerate` answer `unsupported` ("wave 7,
//! strand E") until the strand fills the bodies; names, argument names and types stay.
//! `lockfile_conflicted` and `lockfile_plan` only read (`READ_ONLY`); `lockfile_regenerate` is
//! the operation `lockfile-regenerate`, class `Log`.

use gt_app::AppError;
use gt_app::lockfile::{LockfileService as _, Lockfiles, RegeneratePlan};
use gt_app::oplog::OperationResult;
use tauri::State;

use crate::tabs::Tabs;

/// The conflicted lockfiles of the active repository, each with its plan.
#[tauri::command]
pub fn lockfile_conflicted(tabs: State<'_, Tabs>) -> Result<Vec<RegeneratePlan>, AppError> {
    Lockfiles.conflicted(&tabs.active_path()?)
}

#[tauri::command]
pub fn lockfile_plan(path: String, tabs: State<'_, Tabs>) -> Result<RegeneratePlan, AppError> {
    Lockfiles.plan(&tabs.active_path()?, &path)
}

/// Runs the plan the user confirmed.
#[tauri::command]
pub fn lockfile_regenerate(
    plan: RegeneratePlan,
    tabs: State<'_, Tabs>,
) -> Result<OperationResult, AppError> {
    Lockfiles.regenerate(&tabs.active_path()?, &plan)
}

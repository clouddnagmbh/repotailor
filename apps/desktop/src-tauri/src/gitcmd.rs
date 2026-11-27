// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 4, strand A: paste a Git command (`gt_app::gitcmd::GitCommandService`).
//! Interface stubs: every command answers `unsupported` ("wave 4, strand A") from `gt-app` until
//! the strand fills the bodies; names, argument names and types stay.

use gt_app::AppError;
use gt_app::git::types::actions::GitAction;
use gt_app::gitcmd::{CommandParse, CommandPlan, CommandStep, GitCommandService as _, GitCommands};
use gt_app::oplog::OperationResult;
use tauri::State;

use crate::tabs::Tabs;

/// Parsing works without a tab too (relative paths and revisions then stay unresolved).
#[tauri::command]
pub fn gitcmd_parse(text: String, tabs: State<'_, Tabs>) -> Result<CommandParse, AppError> {
    let path = tabs.active_path().ok();
    GitCommands.parse(path.as_deref(), &text)
}

#[tauri::command]
pub fn gitcmd_plan(step: CommandStep, tabs: State<'_, Tabs>) -> Result<CommandPlan, AppError> {
    GitCommands.plan(&tabs.active_path()?, &step)
}

#[tauri::command]
pub fn gitcmd_run(step: CommandStep, tabs: State<'_, Tabs>) -> Result<OperationResult, AppError> {
    GitCommands.run(&tabs.active_path()?, &step)
}

#[tauri::command]
pub fn gitcmd_command_for(action: GitAction) -> Vec<String> {
    gt_app::gitcmd::command_for(&action)
}

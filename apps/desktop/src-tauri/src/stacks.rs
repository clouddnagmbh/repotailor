// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 3, strand C: Stacked branches and git-flow (`gt_app::stacks::StackService`, `gt_app::flow::FlowService`).
//! Interface stubs: every command answers `unsupported` ("wave 3, strand C") until the strand
//! fills the bodies; names, argument names and types stay.

use gt_app::AppError;
use gt_app::dryrun::DryRun;
use gt_app::flow::{FlowConfig, FlowRequest};
use gt_app::oplog::OperationResult;
use gt_app::stacks::{StackList, StackPullRequest};
use tauri::State;

use crate::tabs::Tabs;

/// The interface stub's answer, after the same check the real command makes first.
fn not_yet<T>(tabs: &Tabs) -> Result<T, AppError> {
    tabs.active_path()?;
    Err(AppError::coming(3, "C", "stacked branches and git-flow"))
}

#[tauri::command]
pub fn stacks_list(tabs: State<'_, Tabs>) -> Result<StackList, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn stacks_track(
    branch: String,
    parent: String,
    tabs: State<'_, Tabs>,
) -> Result<StackList, AppError> {
    let _ = (branch, parent);
    not_yet(&tabs)
}

#[tauri::command]
pub fn stacks_untrack(branch: String, tabs: State<'_, Tabs>) -> Result<StackList, AppError> {
    let _ = branch;
    not_yet(&tabs)
}

#[tauri::command]
pub fn stacks_create(
    name: String,
    parent: String,
    tabs: State<'_, Tabs>,
) -> Result<OperationResult, AppError> {
    let _ = (name, parent);
    not_yet(&tabs)
}

#[tauri::command]
pub fn stacks_restack_plan(from: String, tabs: State<'_, Tabs>) -> Result<DryRun, AppError> {
    let _ = from;
    not_yet(&tabs)
}

#[tauri::command]
pub fn stacks_restack(from: String, tabs: State<'_, Tabs>) -> Result<OperationResult, AppError> {
    let _ = from;
    not_yet(&tabs)
}

#[tauri::command]
pub fn stacks_push(branch: String, tabs: State<'_, Tabs>) -> Result<OperationResult, AppError> {
    let _ = branch;
    not_yet(&tabs)
}

#[tauri::command]
pub fn stacks_pull_requests(
    branch: String,
    tabs: State<'_, Tabs>,
) -> Result<Vec<StackPullRequest>, AppError> {
    let _ = branch;
    not_yet(&tabs)
}

#[tauri::command]
pub fn flow_config(tabs: State<'_, Tabs>) -> Result<FlowConfig, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn flow_init(config: FlowConfig, tabs: State<'_, Tabs>) -> Result<OperationResult, AppError> {
    let _ = config;
    not_yet(&tabs)
}

#[tauri::command]
pub fn flow_start(
    request: FlowRequest,
    tabs: State<'_, Tabs>,
) -> Result<OperationResult, AppError> {
    let _ = request;
    not_yet(&tabs)
}

#[tauri::command]
pub fn flow_finish(
    request: FlowRequest,
    tabs: State<'_, Tabs>,
) -> Result<OperationResult, AppError> {
    let _ = request;
    not_yet(&tabs)
}

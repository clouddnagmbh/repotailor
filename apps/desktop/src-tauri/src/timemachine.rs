// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 2, strand A: the time machine (operation log, snapshots, timeline, restore, recovery) on
//! `gt_app::{oplog, timemachine}`, acting on the active tab. Interface stubs: every command answers
//! `unsupported` ("wave 2, strand A") until the strand fills the bodies; [`setup`] will start the
//! snapshot timer and check for an interrupted operation when a tab opens.

use gt_app::AppError;
use gt_app::dryrun::DryRun;
use gt_app::oplog::{OperationResult, Recovery, RecoveryChoice};
use gt_app::timemachine::{
    RestorePoint, Snapshot, TimeMachineSettings, TimelinePage, TimelineQuery,
};
use tauri::{AppHandle, Runtime, State};

use crate::tabs::Tabs;

/// The interface stub's answer, after the same check the real command makes first.
fn not_yet<T>(tabs: &Tabs) -> Result<T, AppError> {
    tabs.active_path()?;
    Err(AppError::coming(2, "A", "the time machine"))
}

#[tauri::command]
pub fn tm_timeline(query: TimelineQuery, tabs: State<'_, Tabs>) -> Result<TimelinePage, AppError> {
    let _ = query;
    not_yet(&tabs)
}

#[tauri::command]
pub fn tm_snapshot(tabs: State<'_, Tabs>) -> Result<Snapshot, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn tm_restore_plan(point: RestorePoint, tabs: State<'_, Tabs>) -> Result<DryRun, AppError> {
    let _ = point;
    not_yet(&tabs)
}

#[tauri::command]
pub fn tm_restore(point: RestorePoint, tabs: State<'_, Tabs>) -> Result<OperationResult, AppError> {
    let _ = point;
    not_yet(&tabs)
}

#[tauri::command]
pub fn tm_settings(tabs: State<'_, Tabs>) -> Result<TimeMachineSettings, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn tm_set_settings(
    settings: TimeMachineSettings,
    tabs: State<'_, Tabs>,
) -> Result<TimeMachineSettings, AppError> {
    let _ = settings;
    not_yet(&tabs)
}

#[tauri::command]
pub fn tm_recovery(tabs: State<'_, Tabs>) -> Result<Option<Recovery>, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn tm_resolve_recovery(
    choice: RecoveryChoice,
    tabs: State<'_, Tabs>,
) -> Result<Option<OperationResult>, AppError> {
    let _ = choice;
    not_yet(&tabs)
}

/// Called once from `builder()`'s setup: the snapshot timer (strand A). Does nothing yet.
pub fn setup<R: Runtime>(_app: &AppHandle<R>) {}

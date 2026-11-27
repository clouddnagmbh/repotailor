// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 2, strand E: switching branches without a stash (`gt_app::parking::ParkingService`),
//! acting on the active tab. Interface stubs: every command answers `unsupported`
//! ("wave 2, strand E") until the strand fills the bodies.

use gt_app::AppError;
use gt_app::oplog::OperationResult;
use gt_app::parking::{ParkedChanges, ParkingSettings, SwitchOutcome};
use tauri::State;

use crate::tabs::Tabs;

/// The interface stub's answer, after the same check the real command makes first.
fn not_yet<T>(tabs: &Tabs) -> Result<T, AppError> {
    tabs.active_path()?;
    Err(AppError::coming(2, "E", "switching without a stash"))
}

#[tauri::command]
pub fn parking_list(tabs: State<'_, Tabs>) -> Result<Vec<ParkedChanges>, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn parking_switch(target: String, tabs: State<'_, Tabs>) -> Result<SwitchOutcome, AppError> {
    let _ = target;
    not_yet(&tabs)
}

#[tauri::command]
pub fn parking_unpark(branch: String, tabs: State<'_, Tabs>) -> Result<OperationResult, AppError> {
    let _ = branch;
    not_yet(&tabs)
}

#[tauri::command]
pub fn parking_drop(branch: String, tabs: State<'_, Tabs>) -> Result<Vec<ParkedChanges>, AppError> {
    let _ = branch;
    not_yet(&tabs)
}

#[tauri::command]
pub fn parking_settings(tabs: State<'_, Tabs>) -> Result<ParkingSettings, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn parking_set_settings(
    settings: ParkingSettings,
    tabs: State<'_, Tabs>,
) -> Result<ParkingSettings, AppError> {
    let _ = settings;
    not_yet(&tabs)
}

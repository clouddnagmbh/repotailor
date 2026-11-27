// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 2, strand D: the conflict radar (`gt_app::radar::ConflictRadarService`), acting on the
//! active tab; read-only, in memory. Interface stubs: every command answers `unsupported`
//! ("wave 2, strand D") until the strand fills the bodies; [`setup`] will start the background
//! computation.

use gt_app::AppError;
use gt_app::radar::ConflictRadar;
use tauri::{AppHandle, Runtime, State};

use crate::tabs::Tabs;

/// The interface stub's answer, after the same check the real command makes first.
fn not_yet<T>(tabs: &Tabs) -> Result<T, AppError> {
    tabs.active_path()?;
    Err(AppError::coming(2, "D", "the conflict radar"))
}

#[tauri::command]
pub fn radar_get(tabs: State<'_, Tabs>) -> Result<ConflictRadar, AppError> {
    not_yet(&tabs)
}

#[tauri::command]
pub fn radar_refresh(tabs: State<'_, Tabs>) -> Result<ConflictRadar, AppError> {
    not_yet(&tabs)
}

/// Called once from `builder()`'s setup: the background radar (strand D). Does nothing yet.
pub fn setup<R: Runtime>(_app: &AppHandle<R>) {}

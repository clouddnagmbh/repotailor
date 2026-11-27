// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 3, strand H: More Git hosts: Bitbucket, Azure DevOps, Gitea/Forgejo (`gt_app::hosts::HostService`).
//! Interface stubs: every command answers `unsupported` ("wave 3, strand H") until the strand
//! fills the bodies; names, argument names and types stay.

use gt_app::AppError;
use gt_app::hosts::{DetectedHost, HostConfig};
use tauri::State;

use crate::tabs::Tabs;

/// The interface stub's answer, after the same check the real command makes first.
fn not_yet<T>(tabs: &Tabs) -> Result<T, AppError> {
    tabs.active_path()?;
    Err(AppError::coming(3, "H", "more Git hosts"))
}

/// The interface stub's answer for commands that need no repository.
fn coming<T>() -> Result<T, AppError> {
    Err(AppError::coming(3, "H", "more Git hosts"))
}

#[tauri::command]
pub fn hosts_list() -> Result<Vec<HostConfig>, AppError> {
    coming()
}

#[tauri::command]
pub fn hosts_save(host: HostConfig) -> Result<Vec<HostConfig>, AppError> {
    let _ = host;
    coming()
}

#[tauri::command]
pub fn hosts_remove(host: String) -> Result<Vec<HostConfig>, AppError> {
    let _ = host;
    coming()
}

#[tauri::command]
pub fn hosts_detect(tabs: State<'_, Tabs>) -> Result<Option<DetectedHost>, AppError> {
    not_yet(&tabs)
}

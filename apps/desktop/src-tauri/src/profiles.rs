// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 1, strand E: the commands of this strand. Interface commit: every command is
//! registered and answers `unsupported`; the strand replaces the bodies (and keeps the names,
//! argument names and types: the TypeScript side calls them).

use gt_app::AppError;
use gt_app::profiles::{Profile, ProfileList, ResolvedProfile};

#[tauri::command]
pub async fn profiles_list() -> Result<ProfileList, AppError> {
    Err(AppError::not_yet("E", "profiles_list"))
}

#[tauri::command]
pub async fn profiles_save(profile: Profile) -> Result<ProfileList, AppError> {
    let _ = &profile;
    Err(AppError::not_yet("E", "profiles_save"))
}

#[tauri::command]
pub async fn profiles_delete(id: String) -> Result<ProfileList, AppError> {
    let _ = &id;
    Err(AppError::not_yet("E", "profiles_delete"))
}

#[tauri::command]
pub async fn profiles_set_default(id: Option<String>) -> Result<ProfileList, AppError> {
    let _ = &id;
    Err(AppError::not_yet("E", "profiles_set_default"))
}

#[tauri::command]
pub async fn profiles_assign(id: Option<String>) -> Result<ResolvedProfile, AppError> {
    let _ = &id;
    Err(AppError::not_yet("E", "profiles_assign"))
}

#[tauri::command]
pub async fn profiles_resolve() -> Result<ResolvedProfile, AppError> {
    Err(AppError::not_yet("E", "profiles_resolve"))
}

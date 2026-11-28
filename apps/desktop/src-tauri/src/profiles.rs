// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, strand E: the profile commands. `profiles_list`, `_save`, `_delete` and
//! `_set_default` act on `<config dir>/profiles.json`; `profiles_assign` and `profiles_resolve`
//! act on the active tab. Nothing here writes the user's Git configuration.

use rpt_app::AppError;
use rpt_app::profiles::{
    Profile, ProfileList, ProfileLookup as _, Profiles, ProfilesService as _, ResolvedProfile,
};
use std::sync::Arc;

use tauri::State;

use crate::tabs::Tabs;

/// Runs `f` on a blocking thread (it reads Git remotes and files).
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Io {
            message: format!("profiles failed: {e}"),
        })?
}

#[tauri::command]
pub async fn profiles_list(profiles: State<'_, Arc<Profiles>>) -> Result<ProfileList, AppError> {
    profiles.list()
}

#[tauri::command]
pub async fn profiles_save(
    profile: Profile,
    profiles: State<'_, Arc<Profiles>>,
) -> Result<ProfileList, AppError> {
    profiles.save(&profile)
}

#[tauri::command]
pub async fn profiles_delete(
    id: String,
    profiles: State<'_, Arc<Profiles>>,
) -> Result<ProfileList, AppError> {
    profiles.delete(&id)
}

#[tauri::command]
pub async fn profiles_set_default(
    id: Option<String>,
    profiles: State<'_, Arc<Profiles>>,
) -> Result<ProfileList, AppError> {
    profiles.set_default(id.as_deref())
}

#[tauri::command]
pub async fn profiles_assign(
    id: Option<String>,
    once: Option<bool>,
    profiles: State<'_, Arc<Profiles>>,
    tabs: State<'_, Tabs>,
) -> Result<ResolvedProfile, AppError> {
    let path = tabs.active_path()?;
    let profiles = Arc::clone(profiles.inner());
    blocking(move || {
        if once == Some(true) {
            profiles.assign_once(&path, id.as_deref())
        } else {
            profiles.assign(&path, id.as_deref())
        }
    })
    .await
}

#[tauri::command]
pub async fn profiles_resolve(
    profiles: State<'_, Arc<Profiles>>,
    tabs: State<'_, Tabs>,
) -> Result<ResolvedProfile, AppError> {
    let path = tabs.active_path()?;
    let profiles = Arc::clone(profiles.inner());
    blocking(move || profiles.resolve(&path)).await
}

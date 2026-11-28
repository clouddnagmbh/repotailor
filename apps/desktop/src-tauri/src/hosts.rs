// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, strand H: More Git hosts: Bitbucket, Azure DevOps, Gitea/Forgejo
//! (`rpt_app::hosts::HostService`). The list of the user's own hosts is `<config>/hosts.json`,
//! their tokens are in the keychain (`review_set_token`); the review commands pick the provider
//! through `rpt_app::hosts`.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use rpt_app::AppError;
use rpt_app::hosts::{DetectedHost, FileHosts, HostConfig, HostService};
use tauri::State;

use crate::tabs::Tabs;

static HOSTS: OnceLock<FileHosts> = OnceLock::new();

/// Opens the host list in `config_dir` and tells the review seams where it is.
pub fn setup(config_dir: &Path) {
    rpt_app::hosts::set_config_dir(Some(config_dir.to_path_buf()));
    let _ = HOSTS.set(FileHosts::new(
        config_dir,
        Arc::new(rpt_app::sync::keychain()),
    ));
}

fn hosts() -> Result<&'static FileHosts, AppError> {
    HOSTS
        .get()
        .ok_or_else(|| AppError::unsupported("the host list is not set up in this window"))
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Git {
            message: format!("Git failed: {e}"),
        })?
}

#[tauri::command]
pub async fn hosts_list() -> Result<Vec<HostConfig>, AppError> {
    blocking(|| hosts()?.list()).await
}

#[tauri::command]
pub async fn hosts_save(host: HostConfig) -> Result<Vec<HostConfig>, AppError> {
    blocking(move || hosts()?.save(&host)).await
}

#[tauri::command]
pub async fn hosts_remove(host: String) -> Result<Vec<HostConfig>, AppError> {
    blocking(move || hosts()?.remove(&host)).await
}

#[tauri::command]
pub async fn hosts_detect(tabs: State<'_, Tabs>) -> Result<Option<DetectedHost>, AppError> {
    let path = tabs.active_path()?;
    blocking(move || hosts()?.detect(&path)).await
}

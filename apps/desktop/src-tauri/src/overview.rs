// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 8 (interface): the two overviews of the context bar and the branch switcher. Both only
//! read (`READ_ONLY`) and act on the active tab. Names, argument names and types are the
//! interface's. `branches_list` is strand B's, `sync_overview` strand D's (one function each, so
//! the strands touch separate lines).

use rpt_app::AppError;
use rpt_app::branches_overview::{BranchOverview, Branches, BranchesService as _};
use rpt_app::sync_overview::{SyncOverview, SyncOverviewService as _, SyncOverviews};
use tauri::State;

use crate::tabs::Tabs;

async fn blocking<T: Send + 'static>(
    path: std::path::PathBuf,
    f: impl FnOnce(&std::path::Path) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(move || f(&path))
        .await
        .map_err(|e| AppError::Git {
            message: format!("Reading failed: {e}"),
        })?
}

/// Strand B: the rows of the branch switcher.
#[tauri::command]
pub async fn branches_list(tabs: State<'_, Tabs>) -> Result<Vec<BranchOverview>, AppError> {
    blocking(tabs.active_path()?, |p| Branches.list(p)).await
}

/// Strand D: the state of `branch` (`null`: the checked-out one) against its upstream, or
/// against `against` (the compare view).
#[tauri::command]
pub async fn sync_overview(
    branch: Option<String>,
    against: Option<String>,
    tabs: State<'_, Tabs>,
) -> Result<SyncOverview, AppError> {
    blocking(tabs.active_path()?, move |p| {
        SyncOverviews.overview_against(p, branch.as_deref(), against.as_deref())
    })
    .await
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 8 (interface), strand E: local statistics (`gt_app::stats::StatsService`). All three only
//! read (`READ_ONLY`). The body runs on a blocking thread and passes a cancel flag; strand E wires
//! the flag to the window (a closed view cancels), the interface passes one that is never set.

use std::sync::atomic::AtomicBool;

use gt_app::AppError;
use gt_app::stats::{ActivityStats, AuthorStats, ChurnStats, Stats, StatsQuery, StatsService as _};
use tauri::State;

use crate::tabs::Tabs;

async fn blocking<T: Send + 'static>(
    path: std::path::PathBuf,
    f: impl FnOnce(&std::path::Path, &AtomicBool) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(move || f(&path, &AtomicBool::new(false)))
        .await
        .map_err(|e| AppError::Git {
            message: format!("Reading failed: {e}"),
        })?
}

#[tauri::command]
pub async fn stats_activity(
    query: StatsQuery,
    tabs: State<'_, Tabs>,
) -> Result<ActivityStats, AppError> {
    blocking(tabs.active_path()?, move |p, c| {
        Stats.activity(p, &query, c)
    })
    .await
}

#[tauri::command]
pub async fn stats_authors(
    query: StatsQuery,
    tabs: State<'_, Tabs>,
) -> Result<AuthorStats, AppError> {
    blocking(tabs.active_path()?, move |p, c| Stats.authors(p, &query, c)).await
}

#[tauri::command]
pub async fn stats_churn(query: StatsQuery, tabs: State<'_, Tabs>) -> Result<ChurnStats, AppError> {
    blocking(tabs.active_path()?, move |p, c| Stats.churn(p, &query, c)).await
}

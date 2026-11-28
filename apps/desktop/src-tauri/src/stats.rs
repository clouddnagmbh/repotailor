// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 8, strand E: local statistics (`rpt_app::stats::StatsService`). All of them only read
//! (`READ_ONLY`). A call runs on a blocking thread with a cancel flag: a newer call of the same
//! kind stops the older one (the path filter changed), and `stats_cancel` stops every run (the
//! view closed). A stopped call rejects with "cancelled", which the view ignores.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use rpt_app::AppError;
use rpt_app::stats::{
    ActivityStats, AuthorStats, ChurnStats, Stats, StatsQuery, StatsService as _, TabActivity,
};
use tauri::State;

use crate::tabs::Tabs;

/// The flag of the newest run of each kind.
static RUNS: LazyLock<Mutex<HashMap<&'static str, Arc<AtomicBool>>>> =
    LazyLock::new(Default::default);

/// Registers a new run of `kind`; the run before it of the same kind is stopped.
fn begin(kind: &'static str) -> Arc<AtomicBool> {
    let flag = Arc::new(AtomicBool::new(false));
    let mut runs = RUNS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(old) = runs.insert(kind, flag.clone()) {
        old.store(true, Ordering::Relaxed);
    }
    flag
}

/// Stops every run that is still going.
fn cancel_all() {
    let mut runs = RUNS.lock().unwrap_or_else(|e| e.into_inner());
    for flag in runs.values() {
        flag.store(true, Ordering::Relaxed);
    }
    runs.clear();
}

async fn blocking<T: Send + 'static>(
    kind: &'static str,
    path: std::path::PathBuf,
    f: impl FnOnce(&std::path::Path, &AtomicBool) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let flag = begin(kind);
    tauri::async_runtime::spawn_blocking(move || f(&path, &flag))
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
    blocking("activity", tabs.active_path()?, move |p, c| {
        Stats.activity(p, &query, c)
    })
    .await
}

#[tauri::command]
pub async fn stats_authors(
    query: StatsQuery,
    tabs: State<'_, Tabs>,
) -> Result<AuthorStats, AppError> {
    blocking("authors", tabs.active_path()?, move |p, c| {
        Stats.authors(p, &query, c)
    })
    .await
}

#[tauri::command]
pub async fn stats_churn(query: StatsQuery, tabs: State<'_, Tabs>) -> Result<ChurnStats, AppError> {
    blocking("churn", tabs.active_path()?, move |p, c| {
        Stats.churn(p, &query, c)
    })
    .await
}

/// V15: the commits per day of the last 28 days of an **open** tab (not only the active one),
/// for its tooltip and the quick switcher. Reads only; an id that is not an open tab is
/// `not-found`.
#[tauri::command]
pub async fn stats_tab_activity(
    tab: String,
    tabs: State<'_, Tabs>,
) -> Result<TabActivity, AppError> {
    if !tabs.list().tabs.iter().any(|t| t.id == tab) {
        return Err(AppError::not_found(format!(
            "{tab} is not an open repository"
        )));
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    blocking(
        "tab-activity",
        std::path::PathBuf::from(tab),
        move |p, c| rpt_app::stats::tab_activity(p, now, c),
    )
    .await
}

/// The view closed: stop what is still computing.
#[tauri::command]
pub async fn stats_cancel() -> Result<(), AppError> {
    cancel_all();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_run_of_a_kind_stops_the_older_and_cancel_stops_all() {
        let a = begin("t-activity");
        let b = begin("t-activity");
        let c = begin("t-churn");
        assert!(
            a.load(Ordering::Relaxed),
            "the older run of the kind is stopped"
        );
        assert!(!b.load(Ordering::Relaxed) && !c.load(Ordering::Relaxed));
        cancel_all();
        assert!(b.load(Ordering::Relaxed) && c.load(Ordering::Relaxed));
    }
}

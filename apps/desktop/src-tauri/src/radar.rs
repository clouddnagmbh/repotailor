// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 2, strand D: the conflict radar (`rpt_app::radar::Radar`), acting on the active tab;
//! read-only, in memory, no network of its own.
//!
//! [`setup`] keeps one `Radar` for the app (it shares the record of running actions with the
//! background fetch, so it rests while an action runs) and starts a thread that makes a pass over
//! the active tab every [`PASS_EVERY`]: it reads `HEAD`, the target refs and the working copy and
//! recomputes once a change has settled. The commands answer from memory (`radar_get`; only the
//! very first answer of a tab computes) or compute now (`radar_refresh`), both on a blocking
//! thread, so the webview never waits on the radar.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rpt_app::AppError;
use rpt_app::radar::{ConflictRadar, ConflictRadarService as _, Radar};
use tauri::{AppHandle, Manager as _, Runtime, State};

use crate::repos::Workspace;
use crate::tabs::Tabs;

/// How often the background thread looks at the active tab.
pub const PASS_EVERY: Duration = Duration::from_secs(2);

/// The app's radar (managed state).
pub struct RadarState(pub Arc<Radar>);

async fn on_active<T: Send + 'static>(
    tabs: &Tabs,
    radar: &RadarState,
    f: impl FnOnce(&Radar, PathBuf) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let path = tabs.active_path()?;
    let radar = Arc::clone(&radar.0);
    tauri::async_runtime::spawn_blocking(move || f(&radar, path))
        .await
        .map_err(|e| AppError::Git {
            message: format!("Git failed: {e}"),
        })?
}

/// The latest result of the active tab (computed once if there is none yet).
#[tauri::command]
pub async fn radar_get(
    tabs: State<'_, Tabs>,
    radar: State<'_, RadarState>,
) -> Result<ConflictRadar, AppError> {
    on_active(&tabs, &radar, |r, p| r.radar(&p)).await
}

/// Computes the radar of the active tab now.
#[tauri::command]
pub async fn radar_refresh(
    tabs: State<'_, Tabs>,
    radar: State<'_, RadarState>,
) -> Result<ConflictRadar, AppError> {
    on_active(&tabs, &radar, |r, p| r.refresh(&p)).await
}

/// Called once from `builder()`'s setup, after the `Workspace` is managed: the app's radar and
/// its background thread (not during budget measurements, `RPT_PERF_DIR`).
pub fn setup<R: Runtime>(app: &AppHandle<R>) {
    let Some(activity) = app
        .try_state::<Workspace>()
        .map(|ws| Arc::clone(ws.activity()))
    else {
        return;
    };
    let radar = Arc::new(Radar::new(activity));
    app.manage(RadarState(Arc::clone(&radar)));
    if std::env::var_os("RPT_PERF_DIR").is_some() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(PASS_EVERY);
            let Some(tabs) = app.try_state::<Tabs>() else {
                return;
            };
            let open: Vec<PathBuf> = tabs
                .list()
                .tabs
                .into_iter()
                .map(|t| PathBuf::from(t.id))
                .collect();
            radar.retain(&open);
            if let Ok(path) = tabs.active_path() {
                // A failed read (the folder is gone, a damaged repository) is the views' to
                // report; the radar keeps its last answer and tries again on the next pass.
                let _ = radar.tick(&path, Instant::now());
            }
        }
    });
}

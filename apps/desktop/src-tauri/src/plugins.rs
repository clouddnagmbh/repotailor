// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, strand G: WASM plugins: structure diff and mergers (`rpt_app::plugins::PluginService`).
//! The commands run on blocking threads; the file picker is on the Rust side.

use std::path::PathBuf;
use std::sync::Arc;

use rpt_app::AppError;
use rpt_app::plugins::{
    DifferChoice, PluginInfo, PluginService as _, Plugins, StructureDiff, StructureDiffRequest,
};
use tauri::{AppHandle, Manager as _, Runtime, State};
use tauri_plugin_dialog::DialogExt as _;

use crate::tabs::Tabs;

/// The plugin service of the app (state of the window).
pub struct PluginState(pub Arc<Plugins>);

fn state<R: Runtime>(app: &AppHandle<R>) -> Result<Arc<Plugins>, AppError> {
    app.try_state::<PluginState>()
        .map(|s| Arc::clone(&s.0))
        .ok_or_else(|| AppError::unsupported("the plugin folder could not be opened"))
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::unsupported(format!("the task failed: {e}")))?
}

#[tauri::command]
pub async fn plugins_list(app: AppHandle) -> Result<Vec<PluginInfo>, AppError> {
    let s = state(&app)?;
    blocking(move || s.list()).await
}

#[tauri::command]
pub async fn plugins_set_enabled(
    app: AppHandle,
    id: String,
    enabled: bool,
) -> Result<Vec<PluginInfo>, AppError> {
    let s = state(&app)?;
    blocking(move || {
        let list = s.set_enabled(&id, enabled)?;
        s.install_merger();
        Ok(list)
    })
    .await
}

/// An absent `path` opens the file picker (on the Rust side: the capability allows no dialog
/// API); cancelling leaves everything as it is.
#[tauri::command]
pub async fn plugins_install(
    app: AppHandle,
    path: Option<String>,
) -> Result<Vec<PluginInfo>, AppError> {
    let s = state(&app)?;
    let path = match path {
        Some(p) => PathBuf::from(p),
        None => {
            let picked = app
                .dialog()
                .file()
                .set_title("Install a plugin")
                .add_filter("WebAssembly plugin", &["wasm"])
                .blocking_pick_file();
            match picked.and_then(|p| p.into_path().ok()) {
                Some(p) => p,
                None => return blocking(move || s.list()).await,
            }
        }
    };
    blocking(move || {
        let list = s.install(&path)?;
        s.install_merger();
        Ok(list)
    })
    .await
}

#[tauri::command]
pub async fn plugins_remove(app: AppHandle, id: String) -> Result<Vec<PluginInfo>, AppError> {
    let s = state(&app)?;
    blocking(move || {
        let list = s.remove(&id)?;
        s.install_merger();
        Ok(list)
    })
    .await
}

#[tauri::command]
pub async fn structure_differs(
    app: AppHandle,
    path: String,
) -> Result<Vec<DifferChoice>, AppError> {
    let s = state(&app)?;
    blocking(move || s.differs(&path)).await
}

#[tauri::command]
pub async fn structure_diff(
    app: AppHandle,
    request: StructureDiffRequest,
    tabs: State<'_, Tabs>,
) -> Result<StructureDiff, AppError> {
    let worktree = tabs.active_path()?;
    let s = state(&app)?;
    blocking(move || s.diff(&worktree, &request)).await
}

/// Called once from `builder()`'s setup: opens `<config>/plugins/` and `<config>/plugins.json`
/// (the bundled `structure` and `lockfile` plus what the user installed) and makes the merger
/// plugins the file merger of every repository opened from now on. A damaged state file is
/// reported once and the app runs without plugins (the file is never overwritten).
pub fn setup<R: Runtime>(app: &AppHandle<R>) {
    let dir = std::env::var_os("RPT_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| app.path().app_config_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    match Plugins::open(&dir) {
        Ok(plugins) => {
            plugins.install_merger();
            app.manage(PluginState(Arc::new(plugins)));
        }
        Err(e) => eprintln!("RepoTailor: plugins are off: {e}"),
    }
}

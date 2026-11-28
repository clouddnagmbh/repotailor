// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, strand C: the commands behind the tab bar and the sidebar (`repos_*`): per-tab
//! summaries, worktrees, recent repositories, the settings of the background fetch, clone and
//! init, plus the background fetch itself (a thread that starts with the app).
//!
//! Summaries and worktrees are answered only for open tabs: the webview names a tab, never a
//! path of its own choosing. Everything runs on blocking threads (gitoxide reads synchronously).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rpt_app::git::types::repos::GitRepoSummary;
use rpt_app::workspace::{
    self, Activity, BackgroundFetch, CloneRequest, CredentialSource, FetchIssue, SyncSettings,
    WorktreeInfo,
};
use rpt_app::{AppError, RepoSet, RepoTab};
use tauri::{Manager as _, State};
use tauri_plugin_dialog::DialogExt as _;

use crate::tabs::Tabs;

/// First fetch this long after start, so that starting never waits for the network.
const FIRST_PASS_DELAY: Duration = Duration::from_secs(8);
/// How often the background thread looks whether a repository is due (the interval of the
/// settings is per repository and at least 60 seconds).
const PASS_EVERY: Duration = Duration::from_secs(20);

/// What the commands of this strand share: the config folder, which repositories have an action
/// running (the background fetch rests there) and the fetch's record of failures.
pub struct Workspace {
    config_dir: PathBuf,
    activity: Arc<Activity>,
    fetch: BackgroundFetch,
}

impl Workspace {
    pub fn new(config_dir: PathBuf) -> Self {
        let activity = Arc::new(Activity::default());
        Self {
            config_dir,
            fetch: BackgroundFetch::new(Arc::clone(&activity)),
            activity,
        }
    }

    /// Whoever runs an action on a repository (pull, checkout, commit ...) holds a guard from
    /// `activity().begin(<tab id>)` until it is done; the background fetch rests meanwhile.
    pub fn activity(&self) -> &Arc<Activity> {
        &self.activity
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    /// One pass of the background fetch over the open tabs.
    pub fn fetch_pass(&self, tabs: &Tabs, creds: &dyn CredentialSource) -> Vec<String> {
        // A damaged settings file switches nothing on: the user fixes it in the settings first.
        let Ok(settings) = SyncSettings::load(&self.config_dir) else {
            return Vec::new();
        };
        let ids: Vec<String> = tabs.list().tabs.into_iter().map(|t| t.id).collect();
        self.fetch.tick(&ids, &settings, creds, Instant::now())
    }
}

/// Starts the background fetch: a thread of the app that wakes up now and then. It is not a
/// command (it needs no call from the webview) and not measured runs: with `RPT_PERF_DIR` set
/// (budget measurements) it stays off.
pub fn start_background_fetch(app: tauri::AppHandle) {
    if std::env::var_os("RPT_PERF_DIR").is_some() {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_PASS_DELAY);
        loop {
            let (Some(ws), Some(tabs)) = (app.try_state::<Workspace>(), app.try_state::<Tabs>())
            else {
                return;
            };
            // The keychain credential source of the HTTPS remotes (strand F).
            ws.fetch_pass(&tabs, &crate::sync::credentials());
            std::thread::sleep(PASS_EVERY);
        }
    });
}

/// The working tree of an open tab; refuses anything else.
fn open_tab(tabs: &Tabs, id: &str) -> Result<PathBuf, AppError> {
    tabs.list()
        .tabs
        .iter()
        .any(|t| t.id == id)
        .then(|| PathBuf::from(id))
        .ok_or_else(|| AppError::not_found(format!("repository tab {id}")))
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
pub async fn repos_summary(id: String, tabs: State<'_, Tabs>) -> Result<GitRepoSummary, AppError> {
    let path = open_tab(&tabs, &id)?;
    blocking(move || workspace::summary(&id, &path)).await
}

#[tauri::command]
pub async fn repos_worktrees(
    id: String,
    tabs: State<'_, Tabs>,
) -> Result<Vec<WorktreeInfo>, AppError> {
    let path = open_tab(&tabs, &id)?;
    blocking(move || workspace::worktrees(&path)).await
}

/// Repositories opened before (newest first), also those whose tab is closed.
#[tauri::command]
pub async fn repos_recent(ws: State<'_, Workspace>) -> Result<Vec<RepoTab>, AppError> {
    let dir = ws.config_dir().to_path_buf();
    blocking(move || workspace::recent(&dir)).await
}

/// Open repositories whose last background fetch failed.
#[tauri::command]
pub async fn repos_fetch_issues(ws: State<'_, Workspace>) -> Result<Vec<FetchIssue>, AppError> {
    Ok(ws.fetch.issues())
}

#[tauri::command]
pub async fn repos_sync_settings(ws: State<'_, Workspace>) -> Result<SyncSettings, AppError> {
    let dir = ws.config_dir().to_path_buf();
    blocking(move || SyncSettings::load(&dir)).await
}

#[tauri::command]
pub async fn repos_set_sync_settings(
    settings: SyncSettings,
    ws: State<'_, Workspace>,
) -> Result<SyncSettings, AppError> {
    let dir = ws.config_dir().to_path_buf();
    blocking(move || settings.save(&dir)).await
}

/// Clones into the folder of the request, or into the one the picker returns (cancelled: the set
/// is unchanged), then opens the result as a tab. The credentials of HTTPS remotes will come from
/// the keychain with strand F; SSH comes with strand A's connector in `rpt_app::git::options`.
#[tauri::command]
pub async fn repos_clone<R: tauri::Runtime>(
    request: CloneRequest,
    app: tauri::AppHandle<R>,
    tabs: State<'_, Tabs>,
) -> Result<RepoSet, AppError> {
    let parent = match request.parent.as_deref().filter(|p| !p.trim().is_empty()) {
        Some(p) => PathBuf::from(p),
        None => {
            let picked = app
                .dialog()
                .file()
                .set_title("Clone into")
                .blocking_pick_folder();
            match picked.and_then(|p| p.into_path().ok()) {
                Some(p) => p,
                None => return Ok(tabs.list()),
            }
        }
    };
    let cloned = blocking(move || {
        workspace::clone_repository(&request, &parent, &crate::sync::credentials())
    })
    .await?;
    tabs.open(&cloned)
}

/// Folder picker, then `git init` there, opened as a tab (cancelled: the set is unchanged).
#[tauri::command]
pub async fn repos_init(app: tauri::AppHandle, tabs: State<'_, Tabs>) -> Result<RepoSet, AppError> {
    let picked = app
        .dialog()
        .file()
        .set_title("Create repository in")
        .blocking_pick_folder();
    let Some(dir) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(tabs.list());
    };
    let made = blocking(move || workspace::init_repository(&dir)).await?;
    tabs.open(&made)
}

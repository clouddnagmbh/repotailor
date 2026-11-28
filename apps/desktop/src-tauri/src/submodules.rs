// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, strand D: submodules, sparse checkout, linked worktrees
//! (`rpt_app::submodules::SubmoduleService`), acting on the active tab on a blocking thread
//! (`crate::sync::write`: profile, signing, the keychain's credentials, the activity guard of
//! the tab so the background work rests meanwhile). Every write is one operation in the log
//! (snapshot before, undo); clones and fetches use the keychain's HTTPS credentials and the
//! profile's SSH key (`rpt_app::ssh`).

use std::path::Path;

use rpt_app::AppError;
use rpt_app::oplog::OperationResult;
use rpt_app::submodules::{
    GitSubmodules, SparseCheckout, SubmoduleAdd, SubmoduleInfo, SubmoduleService, SubmoduleUpdate,
    WorktreeAdd,
};
use rpt_app::sync::Writer;
use rpt_app::workspace::WorktreeInfo;
use tauri::{AppHandle, Runtime, State};

use crate::tabs::Tabs;

fn service() -> GitSubmodules {
    GitSubmodules {
        credentials: || Box::new(crate::sync::credentials()),
    }
}

async fn run<R: Runtime, T: Send + 'static>(
    tabs: &Tabs,
    app: &AppHandle<R>,
    f: impl FnOnce(&GitSubmodules, &Writer<'_>, &Path) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    crate::sync::write(tabs, app, move |w, p| f(&service(), w, p)).await
}

#[tauri::command]
pub async fn submodules_list<R: Runtime>(
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<Vec<SubmoduleInfo>, AppError> {
    run(&tabs, &app, |s, _, p| s.list(p)).await
}

#[tauri::command]
pub async fn submodules_update<R: Runtime>(
    update: SubmoduleUpdate,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    run(&tabs, &app, move |s, _, p| s.update(p, &update)).await
}

#[tauri::command]
pub async fn submodules_add<R: Runtime>(
    add: SubmoduleAdd,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    run(&tabs, &app, move |s, _, p| s.add(p, &add)).await
}

#[tauri::command]
pub async fn submodules_remove<R: Runtime>(
    path: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    run(&tabs, &app, move |s, _, p| s.remove(p, &path)).await
}

/// Commits the new pointers of the submodules at `paths` (interface addition of strand D).
#[tauri::command]
pub async fn submodules_commit<R: Runtime>(
    paths: Vec<String>,
    message: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    run(&tabs, &app, move |_, w, p| {
        rpt_app::submodules::commit_pointer(w, p, &paths, &message)
    })
    .await
}

#[tauri::command]
pub async fn sparse_get<R: Runtime>(
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<SparseCheckout, AppError> {
    run(&tabs, &app, |s, _, p| s.sparse(p)).await
}

#[tauri::command]
pub async fn sparse_set<R: Runtime>(
    sparse: SparseCheckout,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    run(&tabs, &app, move |s, _, p| s.set_sparse(p, &sparse)).await
}

#[tauri::command]
pub async fn worktrees_add<R: Runtime>(
    add: WorktreeAdd,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<WorktreeInfo, AppError> {
    run(&tabs, &app, move |s, _, p| s.add_worktree(p, &add)).await
}

#[tauri::command]
pub async fn worktrees_remove<R: Runtime>(
    name: String,
    force: bool,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<Vec<WorktreeInfo>, AppError> {
    run(&tabs, &app, move |s, _, p| {
        s.remove_worktree(p, &name, force)
    })
    .await
}

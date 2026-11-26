// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! The Git reads of the desktop app (wave 0, gate point G-11): one command per operation of
//! `gt_app::git::read`, acting on the active tab. Wave 0 is read-only, so there is no command
//! here that writes; the TypeScript backend refuses the writes of the views itself.
//!
//! Each command runs on a blocking thread (gitoxide reads files and objects synchronously) and
//! answers with the kit's wire types or an `AppError` (`git`, `git-auth`, `unsupported`, ...).

use std::path::Path;

use gt_app::AppError;
use gt_app::git::read;
use gt_app::git::types::actions::{GitRemote, GitStash, GitUndoEntry};
use gt_app::git::types::files::{GitBlob, GitTreeEntry, GitWorkingCopy};
use gt_app::git::types::graph::{GitChangedFile, GitGraphPage, GitGraphQuery, GitRef};
use gt_app::git::types::history::{GitBlame, GitHistoryPage, GitHistoryQuery, GitReflogEntry};
use gt_app::git::types::plumbing::GitCommitDetails;
use gt_app::git::types::{GitBranch, GitCommit, GitDiff, GitFileCommit, GitStatus};
use tauri::State;

use crate::tabs::Tabs;

/// Runs `f` on a blocking thread with the working tree of the active tab.
async fn on_active<T: Send + 'static>(
    tabs: &Tabs,
    f: impl FnOnce(&Path) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let path = tabs.active_path()?;
    tauri::async_runtime::spawn_blocking(move || f(&path))
        .await
        .map_err(|e| AppError::Git {
            message: format!("Git failed: {e}"),
        })?
}

#[tauri::command]
pub async fn git_status(tabs: State<'_, Tabs>) -> Result<GitStatus, AppError> {
    on_active(&tabs, move |p| read::status(p)).await
}

#[tauri::command]
pub async fn git_diff(path: String, tabs: State<'_, Tabs>) -> Result<GitDiff, AppError> {
    on_active(&tabs, move |p| read::diff(p, &path)).await
}

#[tauri::command]
pub async fn git_log(limit: u32, tabs: State<'_, Tabs>) -> Result<Vec<GitCommit>, AppError> {
    on_active(&tabs, move |p| read::log(p, limit)).await
}

#[tauri::command]
pub async fn git_branches(tabs: State<'_, Tabs>) -> Result<Vec<GitBranch>, AppError> {
    on_active(&tabs, move |p| read::branches(p)).await
}

#[tauri::command]
pub async fn git_rev_parse(rev: String, tabs: State<'_, Tabs>) -> Result<String, AppError> {
    on_active(&tabs, move |p| read::rev_parse(p, &rev)).await
}

#[tauri::command]
pub async fn git_show(
    rev: String,
    path: String,
    tabs: State<'_, Tabs>,
) -> Result<Option<String>, AppError> {
    on_active(&tabs, move |p| read::show(p, &rev, &path)).await
}

#[tauri::command]
pub async fn git_file_log(
    path: String,
    limit: u32,
    tabs: State<'_, Tabs>,
) -> Result<Vec<GitFileCommit>, AppError> {
    on_active(&tabs, move |p| read::file_log(p, &path, limit)).await
}

#[tauri::command]
pub async fn git_graph(
    query: GitGraphQuery,
    tabs: State<'_, Tabs>,
) -> Result<GitGraphPage, AppError> {
    on_active(&tabs, move |p| read::graph(p, &query)).await
}

#[tauri::command]
pub async fn git_refs(tabs: State<'_, Tabs>) -> Result<Vec<GitRef>, AppError> {
    on_active(&tabs, move |p| read::refs(p)).await
}

#[tauri::command]
pub async fn git_changes(
    from: Option<String>,
    to: String,
    tabs: State<'_, Tabs>,
) -> Result<Vec<GitChangedFile>, AppError> {
    on_active(&tabs, move |p| read::changes(p, from.as_deref(), &to)).await
}

#[tauri::command]
pub async fn git_file_diff(
    from: Option<String>,
    to: Option<String>,
    path: String,
    tabs: State<'_, Tabs>,
) -> Result<GitDiff, AppError> {
    on_active(&tabs, move |p| {
        read::file_diff(p, from.as_deref(), to.as_deref(), &path)
    })
    .await
}

#[tauri::command]
pub async fn git_remotes(tabs: State<'_, Tabs>) -> Result<Vec<GitRemote>, AppError> {
    on_active(&tabs, move |p| read::remotes(p)).await
}

#[tauri::command]
pub async fn git_stashes(tabs: State<'_, Tabs>) -> Result<Vec<GitStash>, AppError> {
    on_active(&tabs, move |p| read::stashes(p)).await
}

#[tauri::command]
pub async fn git_last_action(tabs: State<'_, Tabs>) -> Result<Option<GitUndoEntry>, AppError> {
    on_active(&tabs, move |p| read::last_action(p)).await
}

#[tauri::command]
pub async fn git_working_copy(tabs: State<'_, Tabs>) -> Result<GitWorkingCopy, AppError> {
    on_active(&tabs, move |p| read::working_copy(p)).await
}

#[tauri::command]
pub async fn git_file_tree(
    rev: Option<String>,
    dir: String,
    tabs: State<'_, Tabs>,
) -> Result<Vec<GitTreeEntry>, AppError> {
    on_active(&tabs, move |p| read::file_tree(p, rev.as_deref(), &dir)).await
}

#[tauri::command]
pub async fn git_blob(
    rev: Option<String>,
    path: String,
    tabs: State<'_, Tabs>,
) -> Result<GitBlob, AppError> {
    on_active(&tabs, move |p| read::blob(p, rev.as_deref(), &path)).await
}

#[tauri::command]
pub async fn git_blame(
    rev: String,
    path: String,
    tabs: State<'_, Tabs>,
) -> Result<GitBlame, AppError> {
    on_active(&tabs, move |p| read::blame(p, &rev, &path)).await
}

#[tauri::command]
pub async fn git_search_history(
    query: GitHistoryQuery,
    tabs: State<'_, Tabs>,
) -> Result<GitHistoryPage, AppError> {
    on_active(&tabs, move |p| read::search_history(p, &query)).await
}

#[tauri::command]
pub async fn git_reflog(
    name: String,
    limit: u32,
    tabs: State<'_, Tabs>,
) -> Result<Vec<GitReflogEntry>, AppError> {
    on_active(&tabs, move |p| read::reflog(p, &name, limit)).await
}

#[tauri::command]
pub async fn git_commit_info(
    rev: String,
    tabs: State<'_, Tabs>,
) -> Result<GitCommitDetails, AppError> {
    on_active(&tabs, move |p| read::commit_info(p, &rev)).await
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 7, strand B: repository groups (`gt_app::groups::GroupsService`) in `repositories.json`.
//! Interface stubs: every command answers `unsupported` ("wave 7, strand B") from `gt-app` until
//! the strand fills the bodies; names, argument names and types stay. Each command applies its
//! change through `Tabs::change` (a copy, written, then kept) and answers the whole `RepoSet`,
//! like the tab commands; undo class `Inverse` for all writes.

use gt_app::groups::{Groups, GroupsService as _};
use gt_app::{AppError, RepoSet};
use tauri::State;

use crate::tabs::Tabs;

/// The groups are part of the set the tabs answer; this is the same set (read-only).
#[tauri::command]
pub fn tabs_groups_list(tabs: State<'_, Tabs>) -> RepoSet {
    tabs.list()
}

/// Makes a group of `repos` (tab ids, open or not).
#[tauri::command]
pub fn tabs_groups_create(
    name: String,
    repos: Vec<String>,
    tabs: State<'_, Tabs>,
) -> Result<RepoSet, AppError> {
    tabs.change(|set| Groups.create(set, &name, &repos).map(|_| ()))
}

#[tauri::command]
pub fn tabs_groups_rename(
    id: String,
    name: String,
    tabs: State<'_, Tabs>,
) -> Result<RepoSet, AppError> {
    tabs.change(|set| Groups.rename(set, &id, &name))
}

/// Moves `repo` into `group` (at `to`), or out of every group with `None`.
#[tauri::command]
pub fn tabs_groups_assign(
    repo: String,
    group: Option<String>,
    to: Option<usize>,
    tabs: State<'_, Tabs>,
) -> Result<RepoSet, AppError> {
    tabs.change(|set| Groups.assign(set, &repo, group.as_deref(), to))
}

#[tauri::command]
pub fn tabs_groups_collapse(
    id: String,
    collapsed: bool,
    tabs: State<'_, Tabs>,
) -> Result<RepoSet, AppError> {
    tabs.change(|set| Groups.set_collapsed(set, &id, collapsed))
}

/// Deletes the group only; its repositories stay as they are.
#[tauri::command]
pub fn tabs_groups_remove(id: String, tabs: State<'_, Tabs>) -> Result<RepoSet, AppError> {
    tabs.change(|set| Groups.remove(set, &id))
}

/// Opens every member as a tab (the strand does the opening with the tab operations).
#[tauri::command]
pub fn tabs_groups_open(id: String, tabs: State<'_, Tabs>) -> Result<RepoSet, AppError> {
    Groups.members(&tabs.list(), &id)?;
    Err(AppError::coming(7, "B", "opening a group"))
}

/// Closes every open member.
#[tauri::command]
pub fn tabs_groups_close(id: String, tabs: State<'_, Tabs>) -> Result<RepoSet, AppError> {
    Groups.members(&tabs.list(), &id)?;
    Err(AppError::coming(7, "B", "closing a group"))
}

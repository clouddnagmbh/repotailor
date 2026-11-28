// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 7, strand B: repository groups (`rpt_app::groups::GroupsService`) in `repositories.json`.
//! Interface stubs: every command answers `unsupported` ("wave 7, strand B") from `rpt-app` until
//! the strand fills the bodies; names, argument names and types stay. Each command applies its
//! change through `Tabs::change` (a copy, written, then kept) and answers the whole `RepoSet`,
//! like the tab commands; undo class `Inverse` for all writes.

use rpt_app::groups::{Groups, GroupsService as _};
use rpt_app::{AppError, RepoSet};
use std::path::Path;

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

/// Opens every member as a tab, closed ones included (their working trees are found on disk
/// like any opened folder). A member that cannot be opened (moved or deleted) is skipped and
/// stays in the group; only when none could be opened is the first error the answer.
#[tauri::command]
pub fn tabs_groups_open(id: String, tabs: State<'_, Tabs>) -> Result<RepoSet, AppError> {
    open_group(&tabs, &id)
}

/// Closes every open member; the group and its members stay.
#[tauri::command]
pub fn tabs_groups_close(id: String, tabs: State<'_, Tabs>) -> Result<RepoSet, AppError> {
    close_group(&tabs, &id)
}

/// `tabs_groups_open` on a [`Tabs`] (also what the IPC test calls).
pub fn open_group(tabs: &Tabs, id: &str) -> Result<RepoSet, AppError> {
    let members = Groups.members(&tabs.list(), id)?;
    let mut first_error = None;
    let mut opened = 0;
    for member in &members {
        match tabs.open(Path::new(member)) {
            Ok(_) => opened += 1,
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
    }
    match first_error {
        Some(e) if opened == 0 => Err(e),
        _ => Ok(tabs.list()),
    }
}

/// `tabs_groups_close` on a [`Tabs`].
pub fn close_group(tabs: &Tabs, id: &str) -> Result<RepoSet, AppError> {
    let members = Groups.members(&tabs.list(), id)?;
    let mut set = tabs.list();
    for member in &members {
        if set.tabs.iter().any(|t| &t.id == member) {
            set = tabs.close(member)?;
        }
    }
    Ok(set)
}

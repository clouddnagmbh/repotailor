// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Repository groups (wave 7, strand B; interface): named lists of repositories, kept in the
//! app's own `repositories.json` next to the tabs ([`RepoSet`] version 2).
//!
//! The rules (docs/wellen/welle-7.md, decision 2):
//! - A group is `{ id, name, repos, collapsed }`; `repos` holds tab ids (canonical paths), also of
//!   repositories that are not open (the quick switcher's list comes from `recent.json`). A
//!   repository is in at most one group; `assign` moves it.
//! - A group is app state, not repository state (product principle 1): nothing is written into a
//!   repository, and deleting a group never touches its repositories. Undo class `Inverse` (the
//!   opposite command), like the tabs.
//! - "Open group" opens every member as a tab, "close group" closes every open member; the
//!   desktop does that with the tab operations, one write of the file each.
//! - Version 1 files read as "no groups" and are written as version 2 by the next change; a file
//!   of version 3 or higher is an error and is never overwritten ([`crate::repos`]).

use serde::{Deserialize, Serialize};

use crate::{AppError, RepoSet};

/// The longest group name, in characters.
pub const MAX_NAME: usize = 80;

/// A named list of repositories.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoGroup {
    /// Stable, made when the group is created (`g-<unix ms>`).
    pub id: String,
    pub name: String,
    /// Tab ids (canonical working-tree paths) in the order shown; open or not.
    pub repos: Vec<String>,
    /// The tab bar shows the group folded.
    #[serde(default)]
    pub collapsed: bool,
}

/// What the app calls on the in-memory [`RepoSet`] (strand B). The desktop applies each change to
/// a copy, writes the file and only then keeps it, like the tab operations.
pub trait GroupsService: Send + Sync {
    /// Makes a group with the members `repos` (taken out of any group they were in); returns its id.
    fn create(&self, set: &mut RepoSet, name: &str, repos: &[String]) -> Result<String, AppError>;
    fn rename(&self, set: &mut RepoSet, id: &str, name: &str) -> Result<(), AppError>;
    /// Moves `repo` into the group `group` (at `to`, default the end), or out of every group
    /// with `None`.
    fn assign(
        &self,
        set: &mut RepoSet,
        repo: &str,
        group: Option<&str>,
        to: Option<usize>,
    ) -> Result<(), AppError>;
    fn set_collapsed(&self, set: &mut RepoSet, id: &str, collapsed: bool) -> Result<(), AppError>;
    /// Deletes the group; its repositories stay open or closed as they were.
    fn remove(&self, set: &mut RepoSet, id: &str) -> Result<(), AppError>;
    /// The members of group `id` (what "open group" and "close group" act on).
    fn members(&self, set: &RepoSet, id: &str) -> Result<Vec<String>, AppError>;
}

/// The groups of a [`RepoSet`] (body of strand B).
#[derive(Debug, Default, Clone, Copy)]
pub struct Groups;

fn coming<T>() -> Result<T, AppError> {
    Err(AppError::coming(7, "B", "repository groups"))
}

impl GroupsService for Groups {
    fn create(&self, _: &mut RepoSet, _: &str, _: &[String]) -> Result<String, AppError> {
        coming()
    }
    fn rename(&self, _: &mut RepoSet, _: &str, _: &str) -> Result<(), AppError> {
        coming()
    }
    fn assign(
        &self,
        _: &mut RepoSet,
        _: &str,
        _: Option<&str>,
        _: Option<usize>,
    ) -> Result<(), AppError> {
        coming()
    }
    fn set_collapsed(&self, _: &mut RepoSet, _: &str, _: bool) -> Result<(), AppError> {
        coming()
    }
    fn remove(&self, _: &mut RepoSet, _: &str) -> Result<(), AppError> {
        coming()
    }
    fn members(&self, _: &RepoSet, _: &str) -> Result<Vec<String>, AppError> {
        coming()
    }
}

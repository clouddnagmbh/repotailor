// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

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

/// The groups of a [`RepoSet`].
#[derive(Debug, Default, Clone, Copy)]
pub struct Groups;

fn position(set: &RepoSet, id: &str) -> Result<usize, AppError> {
    set.groups
        .iter()
        .position(|g| g.id == id)
        .ok_or_else(|| AppError::not_found(format!("repository group {id}")))
}

/// A trimmed, non-empty name of at most [`MAX_NAME`] characters that no other group uses
/// (compared without regard to case, so `group:<name>` in the quick switcher is unambiguous).
fn checked_name(set: &RepoSet, name: &str, except: Option<&str>) -> Result<String, AppError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::invalid("a group needs a name"));
    }
    if name.chars().count() > MAX_NAME {
        return Err(AppError::invalid(format!(
            "a group name is at most {MAX_NAME} characters"
        )));
    }
    let lower = name.to_lowercase();
    if set
        .groups
        .iter()
        .any(|g| Some(g.id.as_str()) != except && g.name.to_lowercase() == lower)
    {
        return Err(AppError::invalid(format!("a group named {name} exists")));
    }
    Ok(name.to_owned())
}

fn take_out(set: &mut RepoSet, repo: &str) {
    for g in &mut set.groups {
        g.repos.retain(|r| r != repo);
    }
}

fn new_id(set: &RepoSet) -> String {
    let mut ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    loop {
        let id = format!("g-{ms}");
        if set.groups.iter().all(|g| g.id != id) {
            return id;
        }
        ms += 1;
    }
}

impl GroupsService for Groups {
    fn create(&self, set: &mut RepoSet, name: &str, repos: &[String]) -> Result<String, AppError> {
        let name = checked_name(set, name, None)?;
        let id = new_id(set);
        let mut members: Vec<String> = Vec::new();
        for r in repos {
            if !members.contains(r) {
                members.push(r.clone());
            }
        }
        for r in &members {
            take_out(set, r);
        }
        set.groups.push(RepoGroup {
            id: id.clone(),
            name,
            repos: members,
            collapsed: false,
        });
        Ok(id)
    }

    fn rename(&self, set: &mut RepoSet, id: &str, name: &str) -> Result<(), AppError> {
        let i = position(set, id)?;
        set.groups[i].name = checked_name(set, name, Some(id))?;
        Ok(())
    }

    fn assign(
        &self,
        set: &mut RepoSet,
        repo: &str,
        group: Option<&str>,
        to: Option<usize>,
    ) -> Result<(), AppError> {
        let target = group.map(|id| position(set, id)).transpose()?;
        take_out(set, repo);
        if let Some(i) = target {
            let repos = &mut set.groups[i].repos;
            let at = to.map_or(repos.len(), |t| t.min(repos.len()));
            repos.insert(at, repo.to_owned());
        }
        Ok(())
    }

    fn set_collapsed(&self, set: &mut RepoSet, id: &str, collapsed: bool) -> Result<(), AppError> {
        let i = position(set, id)?;
        set.groups[i].collapsed = collapsed;
        Ok(())
    }

    fn remove(&self, set: &mut RepoSet, id: &str) -> Result<(), AppError> {
        let i = position(set, id)?;
        set.groups.remove(i);
        Ok(())
    }

    fn members(&self, set: &RepoSet, id: &str) -> Result<Vec<String>, AppError> {
        Ok(set.groups[position(set, id)?].repos.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RepoTab;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    fn set() -> RepoSet {
        let mut set = RepoSet::default();
        for id in ["/r/a", "/r/b"] {
            set.open(RepoTab {
                id: id.into(),
                name: id.into(),
                location: id.into(),
                linked: false,
            });
        }
        set
    }

    #[test]
    fn a_repository_is_in_at_most_one_group() {
        let mut set = set();
        let one = Groups
            .create(&mut set, "One", &s(&["/r/a", "/r/x"]))
            .unwrap();
        let two = Groups
            .create(&mut set, "Two", &s(&["/r/a", "/r/a"]))
            .unwrap();
        assert_eq!(Groups.members(&set, &one).unwrap(), s(&["/r/x"]));
        assert_eq!(Groups.members(&set, &two).unwrap(), s(&["/r/a"]));
        Groups
            .assign(&mut set, "/r/x", Some(&two), Some(0))
            .unwrap();
        assert_eq!(Groups.members(&set, &two).unwrap(), s(&["/r/x", "/r/a"]));
        assert!(Groups.members(&set, &one).unwrap().is_empty());
        Groups.assign(&mut set, "/r/a", None, None).unwrap();
        assert_eq!(Groups.members(&set, &two).unwrap(), s(&["/r/x"]));
    }

    #[test]
    fn names_are_checked_and_unique() {
        let mut set = set();
        let id = Groups.create(&mut set, "  Work ", &[]).unwrap();
        assert_eq!(set.groups[0].name, "Work");
        assert!(Groups.create(&mut set, "work", &[]).is_err());
        assert!(Groups.create(&mut set, "  ", &[]).is_err());
        assert!(
            Groups
                .create(&mut set, &"x".repeat(MAX_NAME + 1), &[])
                .is_err()
        );
        Groups.rename(&mut set, &id, "WORK").unwrap();
        let other = Groups.create(&mut set, "Other", &[]).unwrap();
        assert!(Groups.rename(&mut set, &other, "work").is_err());
        assert!(matches!(
            Groups.rename(&mut set, "g-none", "Z"),
            Err(AppError::NotFound { .. })
        ));
    }

    #[test]
    fn ids_are_unique_even_in_the_same_millisecond() {
        let mut set = set();
        let ids: Vec<String> = (0..20)
            .map(|i| Groups.create(&mut set, &format!("G{i}"), &[]).unwrap())
            .collect();
        let mut sorted = ids.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), ids.len());
    }

    #[test]
    fn collapse_remove_and_a_failed_assign_changes_nothing() {
        let mut set = set();
        let id = Groups.create(&mut set, "G", &s(&["/r/a"])).unwrap();
        Groups.set_collapsed(&mut set, &id, true).unwrap();
        assert!(set.groups[0].collapsed);
        let before = set.clone();
        assert!(
            Groups
                .assign(&mut set, "/r/a", Some("g-none"), None)
                .is_err()
        );
        assert_eq!(set, before);
        Groups.remove(&mut set, &id).unwrap();
        assert!(set.groups.is_empty());
        assert_eq!(set.tabs.len(), 2, "removing a group keeps its repositories");
    }

    #[test]
    fn closing_a_tab_keeps_its_group_membership() {
        let mut set = set();
        let id = Groups.create(&mut set, "G", &s(&["/r/a"])).unwrap();
        set.close("/r/a").unwrap();
        assert_eq!(Groups.members(&set, &id).unwrap(), s(&["/r/a"]));
    }
}

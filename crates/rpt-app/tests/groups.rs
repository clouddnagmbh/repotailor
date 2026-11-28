// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 7, strand B (docs/wellen/welle-7.md): B-1 the file (version 1 reads and is written as 2,
//! version 3 is refused and never overwritten, writing is atomic) and the rules of B-2 on a
//! `RepoSet` that goes through the file.

use std::fs;

use rpt_app::groups::{Groups, GroupsService};
use rpt_app::{AppError, RepoSet, RepoTab};
use serde_json::{Value, json};

fn tab(id: &str) -> RepoTab {
    RepoTab {
        id: format!("/r/{id}"),
        name: id.into(),
        location: format!("~/{id}"),
        linked: false,
    }
}

fn json_of(path: &std::path::Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn b1_version_1_reads_and_the_next_write_is_version_2() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("repositories.json");
    let v1 = json!({ "version": 1, "tabs": [tab("a")], "active": "/r/a" });
    fs::write(&path, v1.to_string()).unwrap();
    let mut set = RepoSet::load(&path).unwrap();
    assert_eq!(set.tabs.len(), 1);
    assert!(set.groups.is_empty());
    // Untouched, the file stays what it was.
    assert_eq!(json_of(&path)["version"], 1);
    let id = Groups.create(&mut set, "Work", &["/r/a".into()]).unwrap();
    set.save(&path).unwrap();
    let written = json_of(&path);
    assert_eq!(written["version"], 2);
    assert_eq!(written["groups"][0]["id"], json!(id));
    assert_eq!(written["groups"][0]["repos"], json!(["/r/a"]));
    assert_eq!(RepoSet::load(&path).unwrap(), set);
}

#[test]
fn b1_a_set_without_groups_leaves_the_key_out() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("repositories.json");
    RepoSet::default().save(&path).unwrap();
    assert!(json_of(&path).get("groups").is_none());
}

#[test]
fn b1_version_3_is_an_error_and_the_file_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("repositories.json");
    let v3 = json!({ "version": 3, "tabs": [], "active": null, "groups": [], "future": true });
    let text = v3.to_string();
    fs::write(&path, &text).unwrap();
    let err = RepoSet::load(&path).unwrap_err();
    assert!(matches!(err, AppError::Invalid { .. }));
    assert!(err.to_string().contains("newer"), "{err}");
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn b1_writing_is_atomic_and_leaves_no_temporary_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config").join("repositories.json");
    let mut set = RepoSet::default();
    set.open(tab("a"));
    set.save(&path).unwrap();
    let before = fs::read_to_string(&path).unwrap();
    // The file is replaced as a whole (temporary file, then rename).
    let mut changed = set.clone();
    Groups.create(&mut changed, "G", &[]).unwrap();
    changed.save(&path).unwrap();
    assert_ne!(fs::read_to_string(&path).unwrap(), before);
    let names: Vec<_> = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, ["repositories.json"]);
}

#[test]
fn b2_the_rules_hold_across_a_save_and_a_load() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("repositories.json");
    let mut set = RepoSet::default();
    set.open(tab("a"));
    set.open(tab("b"));
    // "/r/c" is not open: groups also hold closed repositories.
    let work = Groups
        .create(&mut set, "Work", &["/r/a".into(), "/r/c".into()])
        .unwrap();
    let home = Groups.create(&mut set, "Home", &["/r/c".into()]).unwrap();
    assert_eq!(Groups.members(&set, &work).unwrap(), ["/r/a"]);
    Groups
        .assign(&mut set, "/r/b", Some(&work), Some(0))
        .unwrap();
    Groups.set_collapsed(&mut set, &home, true).unwrap();
    Groups.rename(&mut set, &work, "Office").unwrap();
    set.save(&path).unwrap();

    let mut set = RepoSet::load(&path).unwrap();
    assert_eq!(Groups.members(&set, &work).unwrap(), ["/r/b", "/r/a"]);
    assert_eq!(Groups.members(&set, &home).unwrap(), ["/r/c"]);
    assert!(set.groups[1].collapsed);
    assert_eq!(set.groups[0].name, "Office");
    // Closing tabs and deleting a group never touch the other's repositories.
    set.close("/r/a").unwrap();
    assert_eq!(Groups.members(&set, &work).unwrap(), ["/r/b", "/r/a"]);
    Groups.remove(&mut set, &work).unwrap();
    assert_eq!(set.tabs.len(), 1);
    assert!(matches!(
        Groups.members(&set, &work),
        Err(AppError::NotFound { .. })
    ));
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The tabs of the desktop app survive a restart, and a failed or refused change never shows.

use std::path::{Path, PathBuf};
use std::process::Command;

use rpt_app::AppError;
use rpt_desktop::tabs::{FILE, Tabs};

fn git_repo(parent: &Path, name: &str) -> PathBuf {
    let dir = parent.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let out = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(out.status.success());
    std::fs::canonicalize(dir).unwrap()
}

#[test]
fn tabs_survive_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join("config");
    let a = git_repo(tmp.path(), "a");
    let b = git_repo(tmp.path(), "b");
    {
        let (tabs, error) = Tabs::load(&config, None);
        assert!(error.is_none());
        tabs.open(&a.join(".")).unwrap();
        tabs.open(&b).unwrap();
        tabs.activate(&a.display().to_string()).unwrap();
        tabs.reorder(&b.display().to_string(), 0).unwrap();
    }
    let (tabs, _) = Tabs::load(&config, None);
    let set = tabs.list();
    assert_eq!(
        set.tabs.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
        ["b", "a"]
    );
    assert_eq!(set.active_tab().unwrap().name, "a");
}

#[test]
fn a_refused_change_leaves_the_tabs_and_the_file_as_they_were() {
    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join("config");
    let a = git_repo(tmp.path(), "a");
    let (tabs, _) = Tabs::load(&config, None);
    tabs.open(&a).unwrap();
    let before = std::fs::read_to_string(config.join(FILE)).unwrap();
    let plain = tmp.path().join("plain");
    std::fs::create_dir(&plain).unwrap();
    if rpt_app::find_worktree(&plain, None).is_err() {
        assert!(matches!(tabs.open(&plain), Err(AppError::NotFound { .. })));
    }
    assert!(matches!(
        tabs.close("/nowhere"),
        Err(AppError::NotFound { .. })
    ));
    assert_eq!(tabs.list().tabs.len(), 1);
    assert_eq!(std::fs::read_to_string(config.join(FILE)).unwrap(), before);
}

#[test]
fn a_damaged_file_is_never_overwritten() {
    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join("config");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join(FILE), "{ damaged").unwrap();
    let a = git_repo(tmp.path(), "a");
    let (tabs, error) = Tabs::load(&config, None);
    assert!(matches!(error, Some(AppError::Invalid { .. })));
    assert!(tabs.list().tabs.is_empty());
    let err = tabs.open(&a).unwrap_err();
    assert!(err.to_string().contains("repair or remove"), "{err}");
    assert!(tabs.list().tabs.is_empty());
    assert_eq!(
        std::fs::read_to_string(config.join(FILE)).unwrap(),
        "{ damaged"
    );
}

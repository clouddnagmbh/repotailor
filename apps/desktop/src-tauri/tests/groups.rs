// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 7, strand B: the `tabs_groups_*` commands through Tauri's own IPC path (command lookup,
//! argument names, `State`, capability) against real repositories: groups survive a restart,
//! "open group" opens closed members, "close group" closes the open ones, a refused change never
//! shows, and a damaged or newer file is never overwritten.

use std::path::{Path, PathBuf};
use std::process::Command;

use rpt_desktop::groups;
use rpt_desktop::tabs::{FILE, Tabs};
use serde_json::{Value, json};
use tauri::WebviewWindow;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;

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

fn app(
    tabs: Tabs,
) -> (
    tauri::App<tauri::test::MockRuntime>,
    WebviewWindow<tauri::test::MockRuntime>,
) {
    let app = mock_builder()
        .manage(tabs)
        .invoke_handler(tauri::generate_handler![
            groups::tabs_groups_list,
            groups::tabs_groups_create,
            groups::tabs_groups_rename,
            groups::tabs_groups_assign,
            groups::tabs_groups_collapse,
            groups::tabs_groups_remove,
            groups::tabs_groups_open,
            groups::tabs_groups_close,
        ])
        .build(tauri::generate_context!())
        .unwrap();
    let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    (app, window)
}

fn call(
    window: &WebviewWindow<tauri::test::MockRuntime>,
    cmd: &str,
    args: Value,
) -> Result<Value, Value> {
    get_ipc_response(
        window,
        InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: "tauri://localhost".parse().unwrap(),
            body: InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|body| body.deserialize::<Value>().unwrap())
}

fn open_names(set: &Value) -> Vec<String> {
    set["tabs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn groups_are_created_opened_closed_and_survive_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join("config");
    let a = git_repo(tmp.path(), "a");
    let b = git_repo(tmp.path(), "b");
    let (a_id, b_id) = (a.display().to_string(), b.display().to_string());
    let (tabs, _) = Tabs::load(&config, None);
    tabs.open(&a).unwrap();
    let (_app, window) = app(tabs);

    let set = call(
        &window,
        "tabs_groups_create",
        json!({ "name": "Work", "repos": [a_id, b_id] }),
    )
    .unwrap();
    let gid = set["groups"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(open_names(&set), ["a"], "b is in the group but not open");

    // Close the group: a closes, both stay members.
    let set = call(&window, "tabs_groups_close", json!({ "id": gid })).unwrap();
    assert!(open_names(&set).is_empty());
    assert_eq!(set["groups"][0]["repos"], json!([a_id, b_id]));

    // Open the group: both open, b from the closed state.
    let set = call(&window, "tabs_groups_open", json!({ "id": gid })).unwrap();
    assert_eq!(open_names(&set), ["a", "b"]);

    let set = call(
        &window,
        "tabs_groups_assign",
        json!({ "repo": a_id, "group": null, "to": null }),
    )
    .unwrap();
    assert_eq!(set["groups"][0]["repos"], json!([b_id]));
    call(
        &window,
        "tabs_groups_collapse",
        json!({ "id": gid, "collapsed": true }),
    )
    .unwrap();
    call(
        &window,
        "tabs_groups_rename",
        json!({ "id": gid, "name": "Office" }),
    )
    .unwrap();

    // A refused change answers an error and changes nothing.
    let err = call(
        &window,
        "tabs_groups_rename",
        json!({ "id": "g-none", "name": "X" }),
    )
    .unwrap_err();
    assert_eq!(err["kind"], "not-found");
    let err = call(&window, "tabs_groups_open", json!({ "id": "g-none" })).unwrap_err();
    assert_eq!(err["kind"], "not-found");

    let (tabs, _) = Tabs::load(&config, None);
    let set = tabs.list();
    assert_eq!(set.groups.len(), 1);
    assert_eq!(set.groups[0].name, "Office");
    assert!(set.groups[0].collapsed);
    assert_eq!(set.groups[0].repos, std::slice::from_ref(&b_id));
    assert_eq!(set.tabs.len(), 2);

    // Deleting the group keeps the repositories open.
    let (_app, window) = app(tabs);
    let set = call(&window, "tabs_groups_remove", json!({ "id": gid })).unwrap();
    assert!(set.get("groups").is_none());
    assert_eq!(open_names(&set), ["a", "b"]);
}

#[test]
fn a_member_that_is_gone_is_skipped_and_stays_in_the_group() {
    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join("config");
    let a = git_repo(tmp.path(), "a");
    let gone = tmp.path().join("gone").display().to_string();
    let (tabs, _) = Tabs::load(&config, None);
    let (_app, window) = app(tabs);
    let set = call(
        &window,
        "tabs_groups_create",
        json!({ "name": "G", "repos": [gone, a.display().to_string()] }),
    )
    .unwrap();
    let gid = set["groups"][0]["id"].as_str().unwrap().to_owned();
    let set = call(&window, "tabs_groups_open", json!({ "id": gid })).unwrap();
    assert_eq!(open_names(&set), ["a"]);
    assert_eq!(set["groups"][0]["repos"].as_array().unwrap().len(), 2);

    // Nothing at all can be opened: the error is the answer.
    let set = call(
        &window,
        "tabs_groups_create",
        json!({ "name": "H", "repos": [tmp.path().join("nope")] }),
    )
    .unwrap();
    let hid = set["groups"][1]["id"].as_str().unwrap().to_owned();
    let err = call(&window, "tabs_groups_open", json!({ "id": hid })).unwrap_err();
    assert!(err["kind"].is_string());
}

#[test]
fn a_newer_or_damaged_file_is_never_overwritten_by_a_group_change() {
    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join("config");
    std::fs::create_dir_all(&config).unwrap();
    let file = config.join(FILE);
    let newer = r#"{ "version": 3, "tabs": [], "active": null, "groups": [] }"#;
    std::fs::write(&file, newer).unwrap();
    let (tabs, error) = Tabs::load(&config, None);
    assert!(error.is_some());
    let (_app, window) = app(tabs);
    let err = call(
        &window,
        "tabs_groups_create",
        json!({ "name": "G", "repos": [] }),
    )
    .unwrap_err();
    assert!(err["kind"].is_string());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), newer);
}

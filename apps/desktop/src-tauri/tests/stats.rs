// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 8 (V15): `stats_tab_activity` through Tauri's own IPC path and capability: it answers
//! 28 numbers for an open tab that is not the active one, and `not-found` for anything else.

use std::path::{Path, PathBuf};
use std::process::Command;

use rpt_desktop::stats;
use rpt_desktop::tabs::Tabs;
use serde_json::{Value, json};
use tauri::WebviewWindow;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;

fn git_repo(parent: &Path, name: &str, commits: usize) -> PathBuf {
    let dir = parent.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| {
        let out = Command::new("git")
            .args(args)
            .current_dir(&dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_AUTHOR_NAME", "A")
            .env("GIT_AUTHOR_EMAIL", "a@example.org")
            .env("GIT_COMMITTER_NAME", "A")
            .env("GIT_COMMITTER_EMAIL", "a@example.org")
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
    };
    run(&["init", "-q", "-b", "main"]);
    for i in 0..commits {
        std::fs::write(dir.join("f.txt"), format!("{i}\n")).unwrap();
        run(&["add", "-A"]);
        run(&["commit", "-q", "-m", &format!("c{i}")]);
    }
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
        .invoke_handler(tauri::generate_handler![stats::stats_tab_activity])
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

#[test]
fn tab_activity_answers_for_any_open_tab_and_nothing_else() {
    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join("config");
    std::fs::create_dir_all(&config).unwrap();
    let a = git_repo(tmp.path(), "a", 3);
    let b = git_repo(tmp.path(), "b", 1);
    let other = git_repo(tmp.path(), "other", 2);
    let (tabs, _) = Tabs::load(&config, None);
    tabs.open(&a).unwrap();
    tabs.open(&b).unwrap(); // b is active, a is not
    let (_app, window) = app(tabs);

    let got = call(
        &window,
        "stats_tab_activity",
        json!({ "tab": a.to_str().unwrap() }),
    )
    .unwrap();
    assert_eq!(got["days"].as_array().unwrap().len(), 28);
    assert_eq!(got["total"], 3, "the three commits were made just now");
    let got = call(
        &window,
        "stats_tab_activity",
        json!({ "tab": b.to_str().unwrap() }),
    )
    .unwrap();
    assert_eq!(got["total"], 1);

    // A repository that is not an open tab is refused.
    let err = call(
        &window,
        "stats_tab_activity",
        json!({ "tab": other.to_str().unwrap() }),
    )
    .unwrap_err();
    assert_eq!(err["kind"], "not-found");
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, strand C: the `repos_*` commands through Tauri's own IPC path (command lookup,
//! argument names, `State`, capability) on a mock runtime, against real repositories. The
//! logic is tested in `rpt-app` (`workspace`, `background_fetch`); here it is the wiring: only
//! open tabs are answered for, settings and recent repositories survive a restart, a clone
//! ends as a tab, and the activity guard stops the background fetch.

use std::path::{Path, PathBuf};
use std::process::Command;

use rpt_app::workspace::NoCredentials;
use rpt_desktop::repos::{self, Workspace};
use rpt_desktop::tabs::Tabs;
use serde_json::{Value, json};
use tauri::WebviewWindow;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;

fn git_cli(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A repository with one commit, one modified file and a linked worktree next to it.
fn repo(parent: &Path) -> PathBuf {
    let dir = parent.join("app");
    std::fs::create_dir_all(&dir).unwrap();
    git_cli(&dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("README.md"), "# App\n").unwrap();
    git_cli(&dir, &["add", "-A"]);
    git_cli(&dir, &["commit", "-q", "-m", "Initial commit"]);
    git_cli(
        &dir,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "review",
            parent.join("app-review").to_str().unwrap(),
        ],
    );
    std::fs::write(dir.join("README.md"), "# App\nedited\n").unwrap();
    std::fs::canonicalize(dir).unwrap()
}

fn app(
    tabs: Tabs,
    workspace: Workspace,
) -> (
    tauri::App<tauri::test::MockRuntime>,
    WebviewWindow<tauri::test::MockRuntime>,
) {
    let app = mock_builder()
        .manage(tabs)
        .manage(workspace)
        .invoke_handler(tauri::generate_handler![
            repos::repos_summary,
            repos::repos_worktrees,
            repos::repos_recent,
            repos::repos_fetch_issues,
            repos::repos_sync_settings,
            repos::repos_set_sync_settings,
            repos::repos_clone,
        ])
        // The app's real context: its capability decides what the window may call.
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
fn summaries_and_worktrees_are_answered_for_open_tabs_only() {
    let tmp = tempfile::tempdir().unwrap();
    let root = repo(tmp.path());
    let config = tmp.path().join("config");
    let (tabs, _) = Tabs::load(&config, None);
    let id = tabs.open(&root).unwrap().active.unwrap();
    let (_app, window) = app(tabs, Workspace::new(config));

    let s = call(&window, "repos_summary", json!({ "id": id })).unwrap();
    assert_eq!(s["id"], json!(id));
    assert_eq!(s["branch"], "main");
    assert_eq!(s["changes"], 1);
    assert_eq!(
        (s["ahead"].as_u64(), s["behind"].as_u64()),
        (Some(0), Some(0))
    );

    let w = call(&window, "repos_worktrees", json!({ "id": id })).unwrap();
    let w = w.as_array().unwrap();
    assert_eq!(w.len(), 2);
    assert_eq!(w[0]["main"], true);
    assert_eq!(w[1]["branch"], "review");

    // The webview names a tab, not a path of its own choosing.
    for cmd in ["repos_summary", "repos_worktrees"] {
        let err = call(&window, cmd, json!({ "id": tmp.path() })).unwrap_err();
        assert_eq!(err["kind"], "not-found", "{cmd}");
    }
}

#[test]
fn settings_and_recent_repositories_survive_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let root = repo(tmp.path());
    let config = tmp.path().join("config");
    {
        let (tabs, _) = Tabs::load(&config, None);
        tabs.open(&root).unwrap();
        let (_app, window) = app(tabs, Workspace::new(config.clone()));
        assert_eq!(
            call(&window, "repos_sync_settings", json!({})).unwrap(),
            json!({ "background_fetch": true, "interval_secs": 300 })
        );
        let stored = call(
            &window,
            "repos_set_sync_settings",
            json!({ "settings": { "background_fetch": false, "interval_secs": 5 } }),
        )
        .unwrap();
        assert_eq!(
            stored,
            json!({ "background_fetch": false, "interval_secs": 60 })
        );
    }
    // A new start, no tab open: the repository is still "recent".
    let (tabs, _) = Tabs::load(&config, None);
    let id = tabs.list().active.unwrap();
    tabs.close(&id).unwrap();
    let (_app, window) = app(tabs, Workspace::new(config));
    assert_eq!(
        call(&window, "repos_sync_settings", json!({})).unwrap()["background_fetch"],
        false
    );
    let recent = call(&window, "repos_recent", json!({})).unwrap();
    assert_eq!(recent[0]["id"], json!(id));
    assert_eq!(
        call(&window, "repos_fetch_issues", json!({})).unwrap(),
        json!([])
    );
}

#[test]
fn a_clone_with_a_folder_ends_as_the_active_tab() {
    let tmp = tempfile::tempdir().unwrap();
    let root = repo(tmp.path());
    let config = tmp.path().join("config");
    let (tabs, _) = Tabs::load(&config, None);
    let (_app, window) = app(tabs, Workspace::new(config));
    let into = tmp.path().join("clones");
    std::fs::create_dir(&into).unwrap();

    let set = call(
        &window,
        "repos_clone",
        json!({ "request": { "url": root, "parent": into, "name": "copy" } }),
    )
    .unwrap();
    assert_eq!(set["tabs"].as_array().unwrap().len(), 1);
    assert_eq!(set["tabs"][0]["name"], "copy");
    assert_eq!(set["active"], set["tabs"][0]["id"]);
    assert!(into.join("copy").join(".git").exists());

    // A failure keeps its kind and adds no tab.
    let err = call(
        &window,
        "repos_clone",
        json!({ "request": { "url": tmp.path().join("nothing"), "parent": into } }),
    )
    .unwrap_err();
    assert_eq!(err["kind"], "git");
    let err = call(
        &window,
        "repos_clone",
        json!({ "request": { "url": root, "parent": into, "name": "a/b" } }),
    )
    .unwrap_err();
    assert_eq!(err["kind"], "invalid");
}

#[test]
fn the_background_fetch_rests_while_an_action_runs() {
    let tmp = tempfile::tempdir().unwrap();
    let root = repo(tmp.path());
    // A second clone is the "remote" of `root`'s clone; `work` is behind after it commits.
    let server = tmp.path().join("server.git");
    git_cli(
        tmp.path(),
        &[
            "clone",
            "-q",
            "--bare",
            root.to_str().unwrap(),
            server.to_str().unwrap(),
        ],
    );
    let work = tmp.path().join("work");
    git_cli(
        tmp.path(),
        &[
            "clone",
            "-q",
            server.to_str().unwrap(),
            work.to_str().unwrap(),
        ],
    );
    let other = tmp.path().join("other");
    git_cli(
        tmp.path(),
        &[
            "clone",
            "-q",
            server.to_str().unwrap(),
            other.to_str().unwrap(),
        ],
    );
    std::fs::write(other.join("n.txt"), "n\n").unwrap();
    git_cli(&other, &["add", "-A"]);
    git_cli(&other, &["commit", "-q", "-m", "n"]);
    git_cli(&other, &["push", "-q", "origin", "HEAD"]);

    let config = tmp.path().join("config");
    let (tabs, _) = Tabs::load(&config, None);
    let id = tabs.open(&work).unwrap().active.unwrap();
    let workspace = Workspace::new(config);
    let behind = || {
        rpt_app::workspace::summary(&id, Path::new(&id))
            .unwrap()
            .behind
    };
    {
        let _guard = workspace.activity().begin(&id);
        assert!(workspace.fetch_pass(&tabs, &NoCredentials).is_empty());
        assert_eq!(behind(), 0);
    }
    assert_eq!(
        workspace.fetch_pass(&tabs, &NoCredentials),
        std::slice::from_ref(&id)
    );
    assert_eq!(behind(), 1);
}

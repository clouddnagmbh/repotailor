// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, strand E: the LFS commands through Tauri's IPC and capability on a mock runtime,
//! against a real repository. LFS itself (pointers, transfers, smudge and clean, undo) is tested
//! in `rpt-app` (`tests/lfs.rs`); here it is the wiring: status, track and untrack as operations,
//! progress, and the refusals in plain words.

use std::path::{Path, PathBuf};
use std::process::Command;

use rpt_desktop::lfs;
use rpt_desktop::tabs::Tabs;
use serde_json::{Value, json};
use tauri::WebviewWindow;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A repository with `*.bin` tracked and one LFS file whose object is not here (a clone without
/// `git-lfs`).
fn repo(parent: &Path) -> PathBuf {
    let dir = parent.join("app");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "Ada"]);
    git(&dir, &["config", "user.email", "ada@example.org"]);
    std::fs::write(
        dir.join(".gitattributes"),
        "*.bin filter=lfs diff=lfs merge=lfs -text\n",
    )
    .unwrap();
    let p = rpt_app::lfs::pointer::of(b"big content\n");
    std::fs::write(dir.join("a.bin"), rpt_app::lfs::pointer::encode(&p)).unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "init"]);
    dir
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
            lfs::lfs_status,
            lfs::lfs_pull,
            lfs::lfs_track,
            lfs::lfs_untrack,
            lfs::lfs_progress,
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

#[test]
fn without_an_open_tab_the_commands_say_not_found() {
    let tmp = tempfile::tempdir().unwrap();
    let (tabs, _) = Tabs::load(&tmp.path().join("config"), None);
    let (_app, window) = app(tabs);
    for (cmd, args) in [
        ("lfs_status", json!({})),
        ("lfs_track", json!({ "pattern": "*.psd" })),
    ] {
        assert_eq!(
            call(&window, cmd, args).unwrap_err()["kind"],
            "not-found",
            "{cmd}"
        );
    }
}

#[test]
fn status_track_untrack_and_progress_on_the_active_tab() {
    rpt_app::undo::install_operation_log(rpt_app::timemachine::operation_log());
    let tmp = tempfile::tempdir().unwrap();
    let root = repo(tmp.path());
    let (tabs, _) = Tabs::load(&tmp.path().join("config"), None);
    tabs.open(&root).unwrap();
    let (_app, window) = app(tabs);
    let c =
        |cmd: &str, args: Value| call(&window, cmd, args).unwrap_or_else(|e| panic!("{cmd}: {e}"));

    let status = c("lfs_status", json!({}));
    assert_eq!(status["enabled"], true);
    assert_eq!(status["patterns"], json!(["*.bin"]));
    assert_eq!(status["files"][0]["path"], "/a.bin");
    assert_eq!(status["files"][0]["downloaded"], false);
    assert_eq!(c("lfs_progress", json!({})), Value::Null);

    let done = c("lfs_track", json!({ "pattern": "*.psd" }));
    assert_eq!(done["operation"]["action"], "lfs-track");
    assert_eq!(done["reload"], true);
    assert_eq!(
        std::fs::read_to_string(root.join(".gitattributes")).unwrap(),
        "*.bin filter=lfs diff=lfs merge=lfs -text\n*.psd filter=lfs diff=lfs merge=lfs -text\n"
    );
    let twice = call(&window, "lfs_track", json!({ "pattern": "*.psd" })).unwrap_err();
    assert_eq!(twice["kind"], "invalid");
    assert_eq!(twice["message"], "*.psd is already tracked by LFS.");

    let undone = c("lfs_untrack", json!({ "pattern": "*.psd" }));
    assert_eq!(undone["operation"]["action"], "lfs-untrack");
    assert_eq!(c("lfs_status", json!({}))["patterns"], json!(["*.bin"]));

    // No remote to download from: refused in plain words, the pointer stays.
    let pull = call(&window, "lfs_pull", json!({ "paths": [] })).unwrap_err();
    assert_eq!(pull["kind"], "not-found", "{pull}");
    assert!(
        std::fs::read_to_string(root.join("a.bin"))
            .unwrap()
            .starts_with("version https://git-lfs")
    );
}

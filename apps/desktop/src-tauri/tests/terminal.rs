// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 7, strand A: the terminal commands through Tauri's IPC path and the app's capability on a
//! mock runtime: a shell starts in the active tab's working tree, input and output travel as
//! base64 in the `terminal://event` event, and a `git commit` typed there is reported as
//! `changed`. Unix only (the shell is `/bin/sh`).
#![cfg(unix)]

use std::path::Path;
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use rpt_desktop::repos::Workspace;
use rpt_desktop::tabs::Tabs;
use rpt_desktop::terminal;
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{Listener as _, WebviewWindow};

fn git_cli(dir: &Path, args: &[&str]) {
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

fn events(rx: &Receiver<Value>, mut until: impl FnMut(&Value) -> bool, secs: u64) -> Option<Value> {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if let Ok(e) = rx.recv_timeout(Duration::from_millis(100))
            && until(&e)
        {
            return Some(e);
        }
    }
    None
}

/// The app's real context (its capability decides what the window may call: the three-way
/// registration), with the terminal's sessions as state.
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
            terminal::terminal_settings,
            terminal::terminal_set_settings,
            terminal::terminal_spawn,
            terminal::terminal_list,
            terminal::terminal_write,
            terminal::terminal_resize,
            terminal::terminal_close,
        ])
        .build(tauri::generate_context!())
        .unwrap();
    let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    terminal::setup(app.handle());
    (app, window)
}

#[test]
fn the_commands_start_a_shell_in_the_active_worktree_and_report_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("app").canonicalize_or_create();
    git_cli(&repo, &["init", "-q", "-b", "main"]);
    git_cli(
        &repo,
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@e.org",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "first",
        ],
    );
    let (tabs, _) = Tabs::load(&tmp.path().join("config"), None);
    tabs.open(&repo).unwrap();

    let (app, window) = app(tabs, Workspace::new(tmp.path().join("config")));
    let (tx, rx) = channel();
    app.listen(rpt_terminal::EVENT, move |e| {
        let _ = tx.send(serde_json::from_str::<Value>(e.payload()).unwrap());
    });

    let session = call(
        &window,
        "terminal_spawn",
        json!({ "shell": "/bin/sh", "size": { "rows": 24, "cols": 80 } }),
    )
    .unwrap();
    let id = session["id"].as_str().unwrap().to_string();
    assert_eq!(session["worktree"], repo.to_string_lossy().as_ref());
    assert_eq!(
        call(&window, "terminal_list", json!({ "worktree": null }))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let type_line = |line: &str| {
        call(
            &window,
            "terminal_write",
            json!({ "session": id, "data": STANDARD.encode(format!("{line}\n")) }),
        )
        .unwrap();
    };
    type_line("echo marker=$REPOTAILOR");
    let mut text = String::new();
    let seen = events(
        &rx,
        |e| {
            if e["kind"] == "output" && e["session"] == id.as_str() {
                text.push_str(&String::from_utf8_lossy(
                    &STANDARD.decode(e["data"].as_str().unwrap()).unwrap(),
                ));
            }
            text.contains("marker=1")
        },
        10,
    );
    assert!(seen.is_some(), "output was: {text}");

    call(
        &window,
        "terminal_resize",
        json!({ "session": id, "size": { "rows": 30, "cols": 100 } }),
    )
    .unwrap();
    type_line(
        "echo y > f.txt && git add f.txt && git -c user.name=T -c user.email=t@e.org commit -q -m second",
    );
    assert!(
        events(
            &rx,
            |e| e["kind"] == "changed" && e["session"] == id.as_str(),
            15
        )
        .is_some()
    );

    call(&window, "terminal_close", json!({ "session": id })).unwrap();
    assert!(
        call(&window, "terminal_list", json!({ "worktree": null }))
            .unwrap()
            .as_array()
            .unwrap()
            .is_empty()
    );
    let err = call(
        &window,
        "terminal_write",
        json!({ "session": id, "data": "" }),
    )
    .unwrap_err();
    assert_eq!(err["kind"], "not-found");
}

#[test]
fn without_an_open_tab_spawn_says_not_found() {
    let tmp = tempfile::tempdir().unwrap();
    let (tabs, _) = Tabs::load(&tmp.path().join("config"), None);
    let (_app, window) = app(tabs, Workspace::new(tmp.path().join("config")));
    let err = call(
        &window,
        "terminal_spawn",
        json!({ "shell": null, "size": { "rows": 24, "cols": 80 } }),
    )
    .unwrap_err();
    assert_eq!(err["kind"], "not-found");
}

trait CanonicalizeOrCreate {
    fn canonicalize_or_create(self) -> std::path::PathBuf;
}

impl CanonicalizeOrCreate for std::path::PathBuf {
    fn canonicalize_or_create(self) -> std::path::PathBuf {
        std::fs::create_dir_all(&self).unwrap();
        self.canonicalize().unwrap()
    }
}

/// The terminal's choices are in `<config>/settings.json` (the `terminal` key), through the same
/// IPC path: nothing stored answers `null`, a save answers what was stored (font size clamped).
#[test]
fn the_settings_are_stored_in_the_config_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join("config");
    let (tabs, _) = Tabs::load(&config, None);
    let (_app, window) = app(tabs, Workspace::new(config.clone()));

    assert_eq!(
        call(&window, "terminal_settings", json!({})).unwrap(),
        Value::Null
    );
    let stored = call(
        &window,
        "terminal_set_settings",
        json!({ "settings": { "enabled": true, "shell": " /bin/zsh ", "font_size": 40 } }),
    )
    .unwrap();
    assert_eq!(
        stored,
        json!({ "enabled": true, "shell": "/bin/zsh", "font_size": 28 })
    );
    assert_eq!(
        call(&window, "terminal_settings", json!({})).unwrap(),
        stored
    );
    let file = std::fs::read_to_string(config.join("settings.json")).unwrap();
    assert!(file.contains("\"terminal\""), "{file}");
}

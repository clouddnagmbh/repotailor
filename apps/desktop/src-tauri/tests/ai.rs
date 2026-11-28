// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 4, strand E: the AI commands through Tauri's own IPC path (command lookup, argument names,
//! `State`, the capability, serialization) on a mock runtime, against a real repository and a
//! provider stub on loopback (the native transport, no other network). The behaviour is tested in
//! `rpt-app`; here it is the wiring: the first use of a profile needs the preview, the call runs on
//! the active tab and streams `ai://event`, and no command changes the repository or hands a key
//! back.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use rpt_app::ai::AiTaskEvent;
use rpt_app::sync::{SecretError, SecretSlot, SecretStore};
use rpt_desktop::tabs::Tabs;
use rpt_desktop::{ai, sync};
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

#[derive(Default)]
struct Memory(Mutex<HashMap<SecretSlot, String>>);

impl SecretStore for Memory {
    fn get(&self, slot: &SecretSlot) -> Result<Option<String>, SecretError> {
        Ok(self.0.lock().unwrap().get(slot).cloned())
    }
    fn set(&self, slot: &SecretSlot, value: &str) -> Result<(), SecretError> {
        self.0
            .lock()
            .unwrap()
            .insert(slot.clone(), value.to_owned());
        Ok(())
    }
    fn delete(&self, slot: &SecretSlot) -> Result<(), SecretError> {
        self.0.lock().unwrap().remove(slot);
        Ok(())
    }
}

/// A provider on loopback: answers every request with one chat completion and keeps what it got.
fn stub(requests: Arc<Mutex<Vec<String>>>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { break };
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let n = s.read(&mut chunk).unwrap_or(0);
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf).into_owned();
                let Some((head, body)) = text.split_once("\r\n\r\n") else {
                    if n == 0 { break } else { continue }
                };
                let len = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                if body.len() >= len || n == 0 {
                    requests.lock().unwrap().push(text);
                    break;
                }
            }
            let body = r#"{"choices":[{"message":{"role":"assistant","content":"The first commit adds the README."},"finish_reason":"stop"}],"usage":{"prompt_tokens":20,"completion_tokens":8}}"#;
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    port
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
            ai::ai_settings,
            ai::ai_set_settings,
            ai::ai_has_key,
            ai::ai_delete_key,
            ai::ai_has_profile_key,
            ai::ai_set_profile_key,
            ai::ai_delete_profile_key,
            ai::ai_policy,
            ai::ai_set_device_opt_out,
            ai::ai_preview,
            ai::ai_confirm_preview,
            ai::ai_run,
            ai::ai_cancel,
        ])
        // The app's real context: its capability decides what the window may call, so this also
        // proves that every command is allowed (the three-way registration).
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

fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.push((p.clone(), std::fs::read(&p).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, &mut out);
    out
}

#[test]
fn ai_commands_through_ipc() {
    sync::set_secret_store(Box::new(Memory::default()));
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("app");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("README.md"), "# App\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "Initial commit"]);
    let config = tmp.path().join("config");
    let (tabs, _) = Tabs::load(&config, None);
    tabs.open(&dir).unwrap();
    let worktree = tabs.active_path().unwrap();

    let events: Arc<Mutex<Vec<AiTaskEvent>>> = Arc::default();
    let sink = events.clone();
    ai::setup_with(&config, Box::new(move |e| sink.lock().unwrap().push(e)));
    let requests: Arc<Mutex<Vec<String>>> = Arc::default();
    let port = stub(requests.clone());
    let (_app, window) = app(tabs);

    // Off until set up: no settings, nothing leaves, and the call says why.
    assert_eq!(
        call(&window, "ai_settings", json!({})).unwrap(),
        Value::Null
    );
    let explain = json!({ "task": "explain", "target": { "what": "commit", "rev": "HEAD" } });
    let err = call(&window, "ai_run", json!({ "id": "a", "task": explain })).unwrap_err();
    assert_eq!(err["kind"], "invalid", "{err}");
    assert!(requests.lock().unwrap().is_empty());

    // Set up a provider on loopback with a key; the key never comes back.
    let settings = json!({
        "profiles": [{ "id": "local", "label": "Local", "provider": "openai-compatible", "model": "m", "base_url": format!("http://127.0.0.1:{port}/v1") }],
        "roles": {}, "preview": "first-use"
    });
    call(&window, "ai_set_settings", json!({ "settings": settings })).unwrap();
    call(
        &window,
        "ai_set_profile_key",
        json!({ "profile": "local", "key": "k-secret-value" }),
    )
    .unwrap();
    assert_eq!(
        call(&window, "ai_has_profile_key", json!({ "profile": "local" })).unwrap(),
        true
    );
    let back = call(&window, "ai_settings", json!({})).unwrap();
    assert!(!back.to_string().contains("k-secret-value"));
    assert_eq!(
        call(&window, "ai_policy", json!({})).unwrap(),
        json!({ "file_off": false, "device_off": false })
    );

    // The first use needs the preview: it shows the call and nothing has left.
    let preview = call(&window, "ai_preview", json!({ "task": explain })).unwrap();
    assert_eq!(preview["required"], true, "{preview}");
    assert!(
        preview["endpoint"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1")
    );
    assert!(requests.lock().unwrap().is_empty());
    let refused = call(&window, "ai_run", json!({ "id": "b", "task": explain })).unwrap_err();
    assert!(
        refused["message"].as_str().unwrap().contains("confirm"),
        "{refused}"
    );
    assert!(requests.lock().unwrap().is_empty());

    // Confirmed: the call runs on the active tab, streams its events, and changes nothing.
    call(&window, "ai_confirm_preview", json!({ "profile": "local" })).unwrap();
    let before = snapshot(&worktree);
    let result = call(&window, "ai_run", json!({ "id": "c", "task": explain })).unwrap();
    assert_eq!(result["text"], "The first commit adds the README.");
    assert_eq!(result["prompt"], json!({ "id": "explain", "version": 1 }));
    assert_eq!(snapshot(&worktree), before, "the repository changed");
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].contains("Bearer k-secret-value"));
    let body = sent[0].split_once("\r\n\r\n").unwrap().1;
    assert!(!body.contains("k-secret-value"));
    let events = events.lock().unwrap();
    assert!(events.iter().all(|e| e.id == "c"));
    assert!(
        events
            .iter()
            .any(|e| matches!(e.event, rpt_app::ai::AiEvent::Delta { .. }))
    );
    assert!(matches!(
        events.last().map(|e| &e.event),
        Some(rpt_app::ai::AiEvent::Done { .. })
    ));

    // Off for this repository on this device.
    call(&window, "ai_set_device_opt_out", json!({ "off": true })).unwrap();
    assert_eq!(
        call(&window, "ai_policy", json!({})).unwrap()["device_off"],
        true
    );
    assert!(call(&window, "ai_run", json!({ "id": "d", "task": explain })).is_err());
    call(&window, "ai_set_device_opt_out", json!({ "off": false })).unwrap();
    call(&window, "ai_cancel", json!({ "id": "unknown" })).unwrap();
    call(
        &window,
        "ai_delete_profile_key",
        json!({ "profile": "local" }),
    )
    .unwrap();
    assert_eq!(
        call(&window, "ai_has_profile_key", json!({ "profile": "local" })).unwrap(),
        false
    );
}

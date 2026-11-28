// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 7 follow-up F2: the review commands (`review_list`, `review_open`, `review_comments`,
//! `review_ci`, `review_comment`) through Tauri's IPC path and the app's capability on a mock
//! runtime. The Git host is a loopback stub that the user "configured" as a self-hosted GitHub
//! (`<config>/hosts.json`); the token comes from the secret store. The behaviour itself is tested
//! in `rpt-app` (`tests/review.rs`); here it is the wiring and the sad paths.

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};

use rpt_app::hosts::{HostConfig, HostKind, save_file, set_config_dir};
use rpt_app::sync::{SecretError, SecretSlot, SecretStore};
use rpt_desktop::sync;
use rpt_desktop::tabs::Tabs;
use serde_json::{Value, json};
use tauri::WebviewWindow;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;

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

/// `(method and path, authorization header, body)` of each request the stub saw.
type Seen = Arc<Mutex<Vec<(String, Option<String>, Value)>>>;

/// A stub of GitHub's API on a free port: pull request 7 and its comments; everything else 404.
fn stub() -> (u16, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen: Seen = Arc::default();
    let log = Arc::clone(&seen);
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(conn) = conn else { break };
            let mut reader = BufReader::new(conn.try_clone().unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                continue;
            }
            let mut headers = Vec::new();
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                let h = h.trim_end().to_owned();
                if h.is_empty() {
                    break;
                }
                let (k, v) = h.split_once(':').unwrap();
                headers.push((k.trim().to_ascii_lowercase(), v.trim().to_owned()));
            }
            let len: usize = headers
                .iter()
                .find(|(k, _)| k == "content-length")
                .map(|(_, v)| v.parse().unwrap())
                .unwrap_or(0);
            let mut body = vec![0; len];
            reader.read_exact(&mut body).unwrap();
            let line = line.trim().to_owned();
            let target = line.rsplit_once(' ').map(|(a, _)| a).unwrap_or(&line);
            let pull = json!({
                "number": 7, "title": "Pull 7", "state": "open", "draft": false,
                "user": {"login": "bob"},
                "head": {"ref": "feature/x", "sha": "a".repeat(40)},
                "base": {"ref": "main", "sha": "b".repeat(40)},
                "html_url": "https://example.test/acme/app/pull/7",
                "updated_at": "2026-11-27T10:00:00Z"
            });
            let (status, reply) = if target.starts_with("GET /repos/acme/app/pulls/7/comments") {
                (
                    200,
                    json!([{ "id": 1, "user": {"login": "bob"}, "body": "Nit",
                    "created_at": "2026-11-27T10:00:00Z", "path": "a.txt", "line": 2 }]),
                )
            } else if target.starts_with("GET /repos/acme/app/issues/7/comments") {
                (200, json!([]))
            } else if target.starts_with("POST /repos/acme/app/pulls/7/comments") {
                (
                    201,
                    json!({ "id": 9, "user": {"login": "ada"}, "body": "Why?",
                    "created_at": "2026-11-28T09:00:00Z", "path": "a.txt", "line": 3 }),
                )
            } else if target.starts_with("GET /repos/acme/app/pulls/7") {
                (200, pull)
            } else if target.starts_with("GET /repos/acme/app/pulls?") {
                (200, json!([pull]))
            } else if target.starts_with("GET /repos/acme/app/commits/") {
                (200, json!({ "check_runs": [], "statuses": [] }))
            } else {
                (404, json!({ "message": "Not Found" }))
            };
            log.lock().unwrap().push((
                line,
                headers
                    .iter()
                    .find(|(k, _)| k == "authorization")
                    .map(|(_, v)| v.clone()),
                serde_json::from_slice(&body).unwrap_or_default(),
            ));
            let text = reply.to_string();
            let mut out = conn;
            let _ = write!(
                out,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            );
        }
    });
    (port, seen)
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
fn the_review_commands_go_through_ipc_to_the_host_of_origin() {
    sync::set_secret_store(Box::new(Memory::default()));
    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join("config");
    let (port, seen) = stub();
    let host = format!("127.0.0.1:{port}");
    set_config_dir(Some(config.clone()));
    save_file(
        &config.join("hosts.json"),
        &[HostConfig {
            host: host.clone(),
            kind: HostKind::Github,
            api: format!("http://{host}"),
        }],
    )
    .unwrap();

    let dir = tmp.path().join("app");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("README.md"), "# App\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "Initial commit"]);
    let (tabs, _) = Tabs::load(&config, None);
    tabs.open(&dir).unwrap();

    let app = mock_builder()
        .manage(tabs)
        .invoke_handler(tauri::generate_handler![
            sync::review_has_token,
            sync::review_set_token,
            sync::review_list,
            sync::review_open,
            sync::review_comments,
            sync::review_ci,
            sync::review_comment,
        ])
        .build(tauri::generate_context!())
        .unwrap();
    let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();

    // No origin: no Git host to ask, whatever the token.
    for (cmd, args) in [
        ("review_list", json!({})),
        ("review_open", json!({ "number": 7 })),
        ("review_comments", json!({ "number": 7 })),
        ("review_ci", json!({ "number": 7 })),
        (
            "review_comment",
            json!({ "number": 7, "comment": { "path": "a.txt", "line": 3, "body": "Why?" } }),
        ),
    ] {
        assert_eq!(
            call(&window, cmd, args).unwrap_err()["kind"],
            "not-found",
            "{cmd}"
        );
    }
    assert!(seen.lock().unwrap().is_empty());

    git(
        &dir,
        &[
            "remote",
            "add",
            "origin",
            &format!("http://{host}/acme/app.git"),
        ],
    );
    // A host without a token asks for it (the message is the host, never a token).
    let e = call(&window, "review_list", json!({})).unwrap_err();
    assert_eq!(
        (e["kind"].as_str(), e["message"].as_str()),
        (Some("git-auth"), Some(host.as_str()))
    );
    call(
        &window,
        "review_set_token",
        json!({ "host": host, "token": "stub-token-value" }),
    )
    .unwrap();

    let pulls = call(&window, "review_list", json!({})).unwrap();
    assert_eq!(pulls[0]["number"], 7);
    assert_eq!(pulls[0]["source"], "feature/x");
    let comments = call(&window, "review_comments", json!({ "number": 7 })).unwrap();
    assert_eq!(comments[0]["body"], "Nit");
    assert_eq!(
        call(&window, "review_ci", json!({ "number": 7 })).unwrap()["checks"],
        json!([])
    );
    let made = call(
        &window,
        "review_comment",
        json!({ "number": 7, "comment": { "path": "/a.txt", "line": 3, "body": "Why?" } }),
    )
    .unwrap();
    assert_eq!(
        (made["id"].as_str(), made["line"].as_u64()),
        (Some("9"), Some(3))
    );
    // An empty comment is refused before anything is sent.
    let before = seen.lock().unwrap().len();
    let e = call(
        &window,
        "review_comment",
        json!({ "number": 7, "comment": { "path": "a.txt", "line": 3, "body": " " } }),
    )
    .unwrap_err();
    assert_eq!(e["kind"], "invalid");
    assert_eq!(seen.lock().unwrap().len(), before);

    // Opening asks the host for the pull request, then fetches from `origin`: the stub is no Git
    // server, so the fetch fails, with a Git error and nothing changed in the repository.
    let e = call(&window, "review_open", json!({ "number": 7 })).unwrap_err();
    assert_eq!(e["kind"], "git", "{e}");
    assert_eq!(
        git_out(&dir, &["status", "--porcelain=v1", "--branch"]),
        "## main"
    );

    let seen = seen.lock().unwrap();
    // Every call of the host's API carries the token (the fetch probes the Git URL on its own).
    let api: Vec<_> = seen
        .iter()
        .filter(|(l, _, _)| l.contains(" /repos/"))
        .collect();
    assert!(api.len() >= 5);
    assert!(api.iter().all(|(_, auth, _)| {
        auth.as_deref()
            .is_some_and(|a| a.ends_with("stub-token-value"))
    }));
    let post = seen
        .iter()
        .find(|(l, _, _)| l.starts_with("POST "))
        .unwrap();
    assert_eq!(post.2["path"], "a.txt");
    assert_eq!(post.2["commit_id"], "a".repeat(40).as_str());
}

fn git_out(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

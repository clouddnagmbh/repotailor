// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 0, gate point G-11: the Git commands of the desktop app through Tauri's own IPC path
//! (command lookup, argument names, `State`, serialization of results and errors) on a mock
//! runtime, against a real repository. The reads themselves are tested in `gt-app`; here it is
//! the wiring: every command answers for the active tab, errors keep their kind, and none of
//! them changes the repository.

use std::path::{Path, PathBuf};
use std::process::Command;

use gt_desktop::git;
use gt_desktop::tabs::Tabs;
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{Manager as _, WebviewWindow};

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

/// A repository with two commits and a modified and an untracked file.
fn repo(parent: &Path) -> PathBuf {
    let dir = parent.join("app");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    git_cli(&dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("README.md"), "# App\n").unwrap();
    std::fs::write(dir.join("src/lib.rs"), "pub fn a() {}\n").unwrap();
    git_cli(&dir, &["add", "-A"]);
    git_cli(&dir, &["commit", "-q", "-m", "Initial commit"]);
    std::fs::write(dir.join("README.md"), "# App\nmore\n").unwrap();
    git_cli(&dir, &["commit", "-q", "-a", "-m", "Describe the app"]);
    std::fs::write(dir.join("README.md"), "# App\nmore\nedited\n").unwrap();
    std::fs::write(dir.join("new.txt"), "new\n").unwrap();
    std::fs::canonicalize(dir).unwrap()
}

macro_rules! handler {
    ($($name:ident),* $(,)?) => {
        tauri::generate_handler![$(git::$name),*]
    };
}

fn app(
    tabs: Tabs,
) -> (
    tauri::App<tauri::test::MockRuntime>,
    WebviewWindow<tauri::test::MockRuntime>,
) {
    let app = mock_builder()
        .manage(tabs)
        .invoke_handler(handler![
            git_status,
            git_diff,
            git_log,
            git_branches,
            git_rev_parse,
            git_show,
            git_file_log,
            git_graph,
            git_refs,
            git_changes,
            git_file_diff,
            git_remotes,
            git_stashes,
            git_last_action,
            git_working_copy,
            git_file_tree,
            git_blob,
            git_blame,
            git_search_history,
            git_reflog,
            git_commit_info,
        ])
        // The app's real context: its capability decides what the window may call, so this
        // also proves that every command is allowed (the three-way registration).
        .build(tauri::generate_context!())
        .unwrap();
    // The label the capability names.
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

fn porcelain(dir: &Path) -> String {
    let out = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(dir)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn without_an_open_tab_every_command_says_not_found() {
    let tmp = tempfile::tempdir().unwrap();
    let (tabs, _) = Tabs::load(&tmp.path().join("config"), None);
    let (_app, window) = app(tabs);
    let err = call(&window, "git_status", json!({})).unwrap_err();
    assert_eq!(err["kind"], "not-found");
    assert!(err["message"].as_str().unwrap().contains("no repository"));
}

#[test]
fn the_commands_answer_for_the_active_tab_with_the_kits_wire_types() {
    let tmp = tempfile::tempdir().unwrap();
    let root = repo(tmp.path());
    let (tabs, _) = Tabs::load(&tmp.path().join("config"), None);
    tabs.open(&root).unwrap();
    let (app, window) = app(tabs);
    let c =
        |cmd: &str, args: Value| call(&window, cmd, args).unwrap_or_else(|e| panic!("{cmd}: {e}"));

    let status = c("git_status", json!({}));
    assert_eq!(status["branch"], "main");
    assert_eq!(status["files"].as_array().unwrap().len(), 2);
    let copy = c("git_working_copy", json!({}));
    assert_eq!(copy["files"][0]["path"], "/README.md");
    assert_eq!(copy["files"][1]["state"], "untracked");

    let graph = c("git_graph", json!({ "query": { "skip": 0, "limit": 10 } }));
    assert_eq!(graph["commits"].as_array().unwrap().len(), 2);
    assert_eq!(graph["commits"][0]["summary"], "Describe the app");
    assert_eq!(graph["commits"][0]["parents"].as_array().unwrap().len(), 1);
    assert_eq!(c("git_refs", json!({}))[0]["name"], "main");
    assert_eq!(c("git_branches", json!({}))[0]["current"], true);
    assert_eq!(
        c("git_log", json!({ "limit": 5 }))[1]["summary"],
        "Initial commit"
    );

    let head = c("git_rev_parse", json!({ "rev": "HEAD" }));
    let head = head.as_str().unwrap();
    assert_eq!(
        c("git_show", json!({ "rev": head, "path": "/README.md" })),
        "# App\nmore\n"
    );
    let changes = c("git_changes", json!({ "from": null, "to": head }));
    assert_eq!(changes[0]["path"], "/README.md");
    let diff = c(
        "git_file_diff",
        json!({ "from": null, "to": head, "path": "/README.md" }),
    );
    assert_eq!(
        diff["hunks"][0]["lines"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|l| l["kind"] == "added")
            .count(),
        1
    );
    let work = c("git_diff", json!({ "path": "README.md" }));
    assert_eq!(
        work["hunks"][0]["lines"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["text"],
        "edited"
    );

    let tree = c("git_file_tree", json!({ "rev": null, "dir": "/" }));
    assert!(
        tree.as_array()
            .unwrap()
            .iter()
            .any(|e| e["path"] == "/new.txt" && e["state"] == "untracked")
    );
    let blob = c("git_blob", json!({ "rev": "HEAD", "path": "/src/lib.rs" }));
    assert_eq!(blob["text"], "pub fn a() {}\n");
    let blame = c("git_blame", json!({ "rev": "HEAD", "path": "/README.md" }));
    assert_eq!(blame["lines"], 2);
    assert_eq!(blame["hunks"].as_array().unwrap().len(), 2);

    assert_eq!(
        c("git_file_log", json!({ "path": "/README.md", "limit": 5 }))
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let found = c(
        "git_search_history",
        json!({ "query": { "message": "describe", "limit": 5 } }),
    );
    assert_eq!(found["hits"].as_array().unwrap().len(), 1);
    assert!(
        !c("git_reflog", json!({ "name": "HEAD", "limit": 5 }))
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        c("git_commit_info", json!({ "rev": "HEAD" }))["message"],
        "Describe the app\n"
    );
    assert_eq!(c("git_remotes", json!({})), json!([]));
    assert_eq!(c("git_stashes", json!({})), json!([]));
    assert_eq!(c("git_last_action", json!({})), Value::Null);

    // A second tab: the commands follow the active one.
    let other = tmp.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    git_cli(&other, &["init", "-q", "-b", "trunk"]);
    let tabs = app.state::<Tabs>();
    tabs.open(&other).unwrap();
    assert_eq!(
        c("git_status", json!({}))["branch"],
        Value::Null,
        "empty repository, no branch yet"
    );
    tabs.activate(&root.display().to_string()).unwrap();
    assert_eq!(c("git_status", json!({}))["branch"], "main");
}

#[test]
fn a_git_error_keeps_its_kind_and_no_command_changes_the_repository() {
    let tmp = tempfile::tempdir().unwrap();
    let root = repo(tmp.path());
    let (tabs, _) = Tabs::load(&tmp.path().join("config"), None);
    tabs.open(&root).unwrap();
    let (_app, window) = app(tabs);
    let before = porcelain(&root);
    let refs = Command::new("git")
        .args(["for-each-ref"])
        .current_dir(&root)
        .output()
        .unwrap()
        .stdout;
    let index = std::fs::read(root.join(".git/index")).unwrap();

    let err = call(&window, "git_rev_parse", json!({ "rev": "no-such-rev" })).unwrap_err();
    assert_eq!(err["kind"], "git");
    assert!(
        call(
            &window,
            "git_blob",
            json!({ "rev": "HEAD", "path": "/missing.txt" })
        )
        .is_err()
    );
    for (cmd, args) in [
        ("git_status", json!({})),
        ("git_working_copy", json!({})),
        ("git_graph", json!({ "query": { "skip": 0, "limit": 10 } })),
        ("git_file_tree", json!({ "rev": null, "dir": "/" })),
        ("git_blame", json!({ "rev": "HEAD", "path": "/README.md" })),
        ("git_diff", json!({ "path": "README.md" })),
    ] {
        call(&window, cmd, args).unwrap();
    }

    assert_eq!(porcelain(&root), before);
    let after = Command::new("git")
        .args(["for-each-ref"])
        .current_dir(&root)
        .output()
        .unwrap()
        .stdout;
    assert_eq!(after, refs);
    assert_eq!(std::fs::read(root.join(".git/index")).unwrap(), index);
    assert!(!root.join(".git/gittailor").exists());
}

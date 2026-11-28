// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 2, strand C: the dry-run commands through Tauri's IPC and capability on a mock runtime,
//! against a real repository. The dry runs themselves are tested in `rpt-app`; here it is the
//! wiring: a dry run changes nothing, accepting moves the branch to the previewed id, a tab
//! switch drops the dry runs of the other repository.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use rpt_desktop::dryrun;
use rpt_desktop::tabs::Tabs;
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{Manager as _, WebviewWindow};

fn git(dir: &Path, args: &[&str]) -> String {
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
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// `main` and `feature`, diverged.
fn repo(parent: &Path, name: &str) -> PathBuf {
    let dir = parent.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "Ada"]);
    git(&dir, &["config", "user.email", "ada@example.org"]);
    std::fs::write(dir.join("README.md"), "# App\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "init"]);
    git(&dir, &["switch", "-q", "-c", "feature"]);
    std::fs::write(dir.join("feature.txt"), "one\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "feature"]);
    git(&dir, &["switch", "-q", "main"]);
    std::fs::write(dir.join("main.txt"), "main\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "main side"]);
    dir
}

fn bytes(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(p.display().to_string(), std::fs::read(&p).unwrap());
            }
        }
    }
    out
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
            dryrun::dryrun_run,
            dryrun::dryrun_file_diff,
            dryrun::dryrun_accept,
            dryrun::dryrun_discard,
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
    let err = call(
        &window,
        "dryrun_run",
        json!({ "action": { "action": "merge", "from": "feature" } }),
    )
    .unwrap_err();
    assert_eq!(err["kind"], "not-found");
}

#[test]
fn a_dry_run_changes_nothing_and_accepting_gives_the_preview() {
    let tmp = tempfile::tempdir().unwrap();
    let root = repo(tmp.path(), "app");
    let (tabs, _) = Tabs::load(&tmp.path().join("config"), None);
    tabs.open(&root).unwrap();
    let (_app, window) = app(tabs);
    let c =
        |cmd: &str, args: Value| call(&window, cmd, args).unwrap_or_else(|e| panic!("{cmd}: {e}"));

    let before = bytes(&root);
    let dry = c(
        "dryrun_run",
        json!({ "action": { "action": "merge", "from": "feature" } }),
    );
    let id = dry["id"].as_str().unwrap().to_owned();
    let after = dry["refs"][0]["after"].as_str().unwrap().to_owned();
    assert_eq!(dry["exact"], true);
    assert_eq!(dry["graph"]["commits"][0]["oid"], after);
    assert_eq!(dry["files"][0]["path"], "/feature.txt");
    let diff = c(
        "dryrun_file_diff",
        json!({ "id": id, "path": "/feature.txt" }),
    );
    assert_eq!(diff["hunks"][0]["lines"][0]["text"], "one");
    assert_eq!(bytes(&root), before, "a dry run changed the repository");

    // Discarding changes nothing either; the dry run is gone.
    c("dryrun_discard", json!({ "id": id }));
    assert_eq!(bytes(&root), before);
    let gone = call(&window, "dryrun_accept", json!({ "id": id })).unwrap_err();
    assert_eq!(gone["kind"], "not-found");

    let dry = c(
        "dryrun_run",
        json!({ "action": { "action": "merge", "from": "feature" } }),
    );
    // Compare with this dry run's own preview: the first one may lie in another second, and the
    // merge commit's timestamp is part of its id.
    let previewed = dry["refs"][0]["after"].as_str().unwrap().to_owned();
    let done = c("dryrun_accept", json!({ "id": dry["id"] }));
    assert_eq!(done["operation"]["action"], "accept-dry-run");
    assert_eq!(git(&root, &["rev-parse", "HEAD"]), previewed);
    assert_eq!(git(&root, &["status", "--porcelain"]), "");
}

#[test]
fn a_tab_switch_drops_the_dry_runs_of_the_other_repository() {
    let tmp = tempfile::tempdir().unwrap();
    let one = repo(tmp.path(), "one");
    let two = repo(tmp.path(), "two");
    let (tabs, _) = Tabs::load(&tmp.path().join("config"), None);
    let one_id = tabs.open(&one).unwrap().active.unwrap();
    let two_id = tabs.open(&two).unwrap().active.unwrap();
    let (app, window) = app(tabs);
    let c =
        |cmd: &str, args: Value| call(&window, cmd, args).unwrap_or_else(|e| panic!("{cmd}: {e}"));
    let activate = |id: &str| {
        app.state::<Tabs>().activate(id).unwrap();
    };
    let merge = json!({ "action": { "action": "merge", "from": "feature" } });
    let dry = c("dryrun_run", merge.clone());
    activate(&one_id);
    c("dryrun_run", merge);
    activate(&two_id);
    let e = call(&window, "dryrun_accept", json!({ "id": dry["id"] })).unwrap_err();
    assert_eq!(e["kind"], "not-found", "{e}");
}

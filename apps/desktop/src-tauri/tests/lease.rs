// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, strand B: the force-push commands through Tauri's IPC and capability on a mock
//! runtime, against a real repository and a local bare remote. The rules are tested in `rpt-app`
//! and the kit; here it is the wiring: the plan reads only, the push replaces the remote branch
//! under the lease and keeps a backup, its undo (an operation) puts the remote back, the
//! protected branches are read and written in `.git/repotailor/config`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use rpt_app::sync::{SecretError, SecretSlot, SecretStore};
use rpt_desktop::tabs::Tabs;
use rpt_desktop::{lease, sync, undo};
use serde_json::{Value, json};
use tauri::WebviewWindow;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;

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

/// `app` with `origin` (a bare repository next to it) and `feature` pushed, then amended.
fn rewritten(parent: &Path) -> (PathBuf, PathBuf) {
    let remote = parent.join("remote.git");
    git(
        parent,
        &["init", "-q", "--bare", "-b", "main", "remote.git"],
    );
    let dir = parent.join("app");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "Ada"]);
    git(&dir, &["config", "user.email", "ada@example.org"]);
    std::fs::write(dir.join("README.md"), "# App\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "Initial commit"]);
    let url = remote.to_string_lossy().replace('\\', "/");
    git(&dir, &["remote", "add", "origin", &url]);
    git(&dir, &["push", "-q", "-u", "origin", "main"]);
    git(&dir, &["switch", "-q", "-c", "feature"]);
    std::fs::write(dir.join("feature.txt"), "one\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "Feature"]);
    git(&dir, &["push", "-q", "-u", "origin", "feature"]);
    std::fs::write(dir.join("feature.txt"), "one, reviewed\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(
        &dir,
        &["commit", "-q", "--amend", "-m", "Feature (reviewed)"],
    );
    (dir, remote)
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

fn app(
    tabs: Tabs,
) -> (
    tauri::App<tauri::test::MockRuntime>,
    WebviewWindow<tauri::test::MockRuntime>,
) {
    let app = mock_builder()
        .manage(tabs)
        .invoke_handler(tauri::generate_handler![
            lease::lease_protected,
            lease::lease_set_protected,
            lease::lease_plan,
            lease::lease_push,
            undo::undo_undo,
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
    let err = call(&window, "lease_protected", json!({})).unwrap_err();
    assert_eq!(err["kind"], "not-found");
    let err = call(
        &window,
        "lease_plan",
        json!({ "request": { "expect": "" } }),
    )
    .unwrap_err();
    assert_eq!(err["kind"], "not-found");
}

#[test]
fn plan_push_and_undo_through_ipc() {
    sync::set_secret_store(Box::new(Memory::default()));
    rpt_app::undo::install_operation_log(rpt_app::timemachine::operation_log());
    let tmp = tempfile::tempdir().unwrap();
    let (dir, remote) = rewritten(tmp.path());
    let (tabs, _) = Tabs::load(&tmp.path().join("config"), None);
    tabs.open(&dir).unwrap();
    let (_app, window) = app(tabs);
    let c =
        |cmd: &str, args: Value| call(&window, cmd, args).unwrap_or_else(|e| panic!("{cmd}: {e}"));
    let pushed = git(&remote, &["rev-parse", "refs/heads/feature"]);
    let local = git(&dir, &["rev-parse", "HEAD"]);

    // The plan: what the server loses, the lease (what the last fetch saw), the backup.
    let plan = c("lease_plan", json!({ "request": { "expect": "" } }));
    assert!(plan["plan"]["blocked"].is_null(), "{plan}");
    assert_eq!(plan["branch"], "feature");
    assert_eq!(plan["expect"], pushed);
    assert_eq!(plan["local"], local);
    assert_eq!(plan["integrated"], true);
    assert_eq!(plan["overwritten"][0]["summary"], "Feature");
    assert_eq!(plan["plan"]["backup"], true);
    assert_eq!(git(&remote, &["rev-parse", "refs/heads/feature"]), pushed);

    // The push under the lease; a backup keeps what was there.
    let done = c("lease_push", json!({ "request": { "expect": pushed } }));
    assert_eq!(done["operation"]["action"], "force-push");
    assert_eq!(git(&remote, &["rev-parse", "refs/heads/feature"]), local);
    let backups = git(
        &dir,
        &[
            "for-each-ref",
            "--format=%(objectname)",
            "refs/repotailor/backup/",
        ],
    );
    assert!(backups.lines().any(|l| l == pushed), "{backups}");

    // Its undo puts the remote back (with a lease against the pushed tip).
    let id = done["operation"]["id"].as_str().unwrap().to_owned();
    c("undo_undo", json!({ "id": id }));
    assert_eq!(git(&remote, &["rev-parse", "refs/heads/feature"]), pushed);
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]), local, "local stays");
}

#[test]
fn protected_branches_through_ipc() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, _remote) = rewritten(tmp.path());
    let (tabs, _) = Tabs::load(&tmp.path().join("config"), None);
    tabs.open(&dir).unwrap();
    let (_app, window) = app(tabs);
    let c =
        |cmd: &str, args: Value| call(&window, cmd, args).unwrap_or_else(|e| panic!("{cmd}: {e}"));

    let now = c("lease_protected", json!({}));
    assert_eq!(now["source"], "default");
    let set = c(
        "lease_set_protected",
        json!({ "branches": { "patterns": ["main", "feature"], "source": "repository" } }),
    );
    assert_eq!(set["patterns"], json!(["main", "feature"]));
    assert_eq!(
        git(
            &dir,
            &[
                "config",
                "-f",
                ".git/repotailor/config",
                "--get-all",
                "protected.branch"
            ]
        ),
        "main\nfeature"
    );
    let plan = c("lease_plan", json!({ "request": { "expect": "" } }));
    assert_eq!(plan["plan"]["blocked"]["reason"], "protected", "{plan}");
    let err = call(
        &window,
        "lease_set_protected",
        json!({ "branches": { "patterns": ["no spaces"], "source": "repository" } }),
    )
    .unwrap_err();
    assert_eq!(err["kind"], "invalid");
}

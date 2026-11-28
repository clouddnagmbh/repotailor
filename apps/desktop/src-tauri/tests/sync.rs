// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, strand F: the commit and sync commands through Tauri's own IPC path (command lookup,
//! argument names, `State`, the capability, serialization of results and errors) on a mock
//! runtime, against a real repository. The behaviour itself is tested in `rpt-app`; here it is the
//! wiring: a commit runs as an action with an undo, the profile of the managed `Profiles` is the
//! author, credentials go into the secret store and never come back.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use rpt_app::git::types::GitIdentity;
use rpt_app::profiles::{Profile, Profiles, ProfilesService as _};
use rpt_app::sync::{SecretError, SecretSlot, SecretStore};
use rpt_desktop::sync;
use rpt_desktop::tabs::Tabs;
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

fn repo(parent: &Path) -> PathBuf {
    let dir = parent.join("app");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "Ada"]);
    git(&dir, &["config", "user.email", "ada@example.org"]);
    std::fs::write(dir.join("README.md"), "# App\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "Initial commit"]);
    dir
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

macro_rules! handler {
    ($($name:ident),* $(,)?) => {
        tauri::generate_handler![$(sync::$name),*]
    };
}

fn app(
    tabs: Tabs,
    profiles: Arc<Profiles>,
) -> (
    tauri::App<tauri::test::MockRuntime>,
    WebviewWindow<tauri::test::MockRuntime>,
) {
    let app = mock_builder()
        .manage(tabs)
        .manage(profiles)
        .invoke_handler(handler![
            git_plan,
            git_apply,
            git_undo,
            git_commit,
            git_commit_staged,
            git_checkout,
            git_create_branch,
            git_push,
            git_pull,
            git_conflict,
            git_resolve,
            git_resolve_text,
            git_identity,
            git_has_credentials,
            git_set_credentials,
            git_delete_credentials,
            git_scan,
            git_config,
            review_repo,
            review_has_token,
            review_set_token,
            review_delete_token,
            review_create,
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
fn commit_and_sync_commands_through_ipc() {
    sync::set_secret_store(Box::new(Memory::default()));
    let tmp = tempfile::tempdir().unwrap();
    let dir = repo(tmp.path());
    let config = tmp.path().join("config");
    let (tabs, _) = Tabs::load(&config, None);
    tabs.open(&dir).unwrap();
    // The working tree as the commands see it (canonical).
    let worktree = tabs.active_path().unwrap();
    let profiles = Arc::new(Profiles::load(&config, None));
    let (_app, window) = app(tabs, Arc::clone(&profiles));

    // Who commits: the Git configuration, until a profile is chosen.
    assert_eq!(
        call(&window, "git_identity", json!({})).unwrap()["name"],
        "Ada"
    );
    let work = Profile {
        id: "work".into(),
        name: "Work".into(),
        identity: GitIdentity {
            name: "Work Ada".into(),
            email: "ada@work.example".into(),
        },
        ssh_key: None,
        signing: None,
        rules: Vec::new(),
        extensions: Default::default(),
    };
    profiles.save(&work).unwrap();
    profiles.assign_once(&worktree, Some("work")).unwrap();
    assert_eq!(
        call(&window, "git_identity", json!({})).unwrap()["email"],
        "ada@work.example"
    );

    // Plan and apply a commit; the plan uses the Rust argument names.
    std::fs::write(dir.join("README.md"), "# App\nchanged\n").unwrap();
    let action = json!({ "action": "commit", "message": "Change", "paths": ["/README.md"] });
    let plan = call(&window, "git_plan", json!({ "action": action })).unwrap();
    assert!(
        plan["blocked"].is_null() && plan["undoable"] == true,
        "{plan}"
    );
    let done = call(&window, "git_apply", json!({ "action": action })).unwrap();
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%an <%ae>"]),
        "Work Ada <ada@work.example>"
    );
    // The "this once" choice ended with the commit.
    assert_eq!(
        call(&window, "git_identity", json!({})).unwrap()["name"],
        "Ada"
    );
    let id = done["undo"]["id"].as_str().unwrap().to_owned();
    call(&window, "git_undo", json!({ "id": id })).unwrap();
    assert_eq!(git(&dir, &["log", "--format=%s"]), "Initial commit");
    assert_eq!(
        std::fs::read_to_string(dir.join("README.md")).unwrap(),
        "# App\nchanged\n"
    );

    // The direct forms.
    let c = call(
        &window,
        "git_commit",
        json!({ "message": "Direct", "paths": ["README.md"] }),
    )
    .unwrap();
    assert_eq!(c["summary"], "Direct");
    call(
        &window,
        "git_create_branch",
        json!({ "name": "topic", "checkout": true }),
    )
    .unwrap();
    call(&window, "git_checkout", json!({ "branch": "main" })).unwrap();
    assert_eq!(git(&dir, &["branch", "--show-current"]), "main");
    // No remote: push says so in the error's kind and words.
    let e = call(&window, "git_push", json!({})).unwrap_err();
    assert_eq!(e["kind"], "git", "{e}");

    // The scan names the place, the config answers.
    std::fs::write(dir.join("a.env"), "password: hunter2-secret-value\n").unwrap();
    let found = call(&window, "git_scan", json!({ "paths": ["a.env"] })).unwrap();
    assert_eq!(found[0]["line"], 1);
    assert!(!found.to_string().contains("hunter2"));
    assert_eq!(
        call(&window, "git_config", json!({ "key": "user.name" })).unwrap(),
        "Ada"
    );

    // Credentials and tokens: set, asked for, deleted; never read back.
    call(
        &window,
        "git_set_credentials",
        json!({ "host": "example.org", "username": "u", "password": "p" }),
    )
    .unwrap();
    assert_eq!(
        call(
            &window,
            "git_has_credentials",
            json!({ "host": "example.org" })
        )
        .unwrap(),
        true
    );
    call(
        &window,
        "git_delete_credentials",
        json!({ "host": "example.org" }),
    )
    .unwrap();
    assert_eq!(
        call(
            &window,
            "git_has_credentials",
            json!({ "host": "example.org" })
        )
        .unwrap(),
        false
    );
    call(
        &window,
        "review_set_token",
        json!({ "host": "github.com", "token": "t" }),
    )
    .unwrap();
    assert_eq!(
        call(&window, "review_has_token", json!({ "host": "github.com" })).unwrap(),
        true
    );
    call(
        &window,
        "review_delete_token",
        json!({ "host": "github.com" }),
    )
    .unwrap();
    // No origin: no review repository, and no pull request.
    assert_eq!(
        call(&window, "review_repo", json!({})).unwrap(),
        Value::Null
    );
    let pull = json!({ "title": "t", "body": "", "head": "topic", "base": "main", "draft": false });
    assert_eq!(
        call(&window, "review_create", json!({ "pull": pull })).unwrap_err()["kind"],
        "not-found"
    );
}

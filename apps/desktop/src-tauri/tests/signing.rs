// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, strand D: the signing commands through Tauri's IPC path and the app's capability on
//! a mock runtime. The signing itself is tested in `rpt-sign` against real `git`; here it is the
//! wiring: `git_verify` answers for the active tab with the kit's wire type, the settings
//! commands answer with `rpt_app::signing` types. Nothing here writes (the allowed signers file
//! of the user is not touched).

use std::path::Path;
use std::process::Command;

use rpt_desktop::signing;
use rpt_desktop::tabs::Tabs;
use serde_json::{Value, json};
use tauri::Manager as _;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;

fn git_cli(dir: &Path, args: &[&str]) -> String {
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
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn call(
    window: &tauri::WebviewWindow<tauri::test::MockRuntime>,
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
fn verify_and_capabilities_through_ipc() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("app");
    std::fs::create_dir_all(&dir).unwrap();
    git_cli(&dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("README.md"), "# App\n").unwrap();
    git_cli(&dir, &["add", "-A"]);
    git_cli(
        &dir,
        &["commit", "-q", "--no-gpg-sign", "-m", "Initial commit"],
    );
    let head = git_cli(&dir, &["rev-parse", "HEAD"]).trim().to_owned();

    let (tabs, _) = Tabs::load(&tmp.path().join("config"), None);
    let app = mock_builder()
        .manage(tabs)
        .invoke_handler(tauri::generate_handler![
            signing::signing_capabilities,
            signing::signing_allowed_signers,
            signing::git_verify,
        ])
        .build(tauri::generate_context!())
        .unwrap();
    let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();

    // No tab: not found, like every command on the active tab.
    let err = call(&window, "git_verify", json!({ "oids": ["HEAD"] })).unwrap_err();
    assert_eq!(err["kind"], "not-found");

    app.state::<Tabs>().open(&dir).unwrap();
    let checks = call(&window, "git_verify", json!({ "oids": ["HEAD"] })).unwrap();
    assert_eq!(checks, json!([{ "oid": head, "state": "unsigned" }]));
    let err = call(&window, "git_verify", json!({ "oids": ["nope"] })).unwrap_err();
    assert_eq!(err["kind"], "git");

    let caps = call(&window, "signing_capabilities", json!({})).unwrap();
    assert!(caps["allowed_signers_file"].is_string(), "{caps}");
    assert!(call(&window, "signing_allowed_signers", json!({})).is_ok());
}

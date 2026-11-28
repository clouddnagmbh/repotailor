// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! D-1: calls reach the window through the queue and the event; the commands run through Tauri's
//! IPC path and the app's capability on a mock runtime. The queue is process-global, so one test
//! walks the whole story.

use std::sync::{Arc, Mutex};

use rpt_app::open::{DeepLink, EVENT};
use rpt_desktop::open;
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{Listener as _, WebviewWindow};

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
fn calls_wait_for_the_window_then_arrive_as_events() {
    let app = mock_builder()
        .invoke_handler(tauri::generate_handler![
            open::open_parse_link,
            open::open_take_pending
        ])
        .build(tauri::generate_context!())
        .unwrap();
    let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let handle = app.handle();

    // The command line of a second start: a clone link, a broken link, a folder, a file.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("f.txt"), "x").unwrap();
    let args: Vec<String> = [
        "repotailor://clone?url=https://github.com/acme/app.git",
        "repotailor://clone?url=file:///etc",
        dir.path().to_str().unwrap(),
        "f.txt",
    ]
    .map(String::from)
    .to_vec();
    open::handle_args(handle, &args, Some(dir.path()));

    // The window asks once: both good calls, in order; the queue is empty afterwards.
    let got = call(&window, "open_take_pending", json!({})).unwrap();
    assert_eq!(
        got,
        json!([
            { "kind": "clone", "url": "https://github.com/acme/app.git" },
            { "kind": "open", "path": dir.path().to_str().unwrap() },
        ])
    );
    assert_eq!(
        call(&window, "open_take_pending", json!({})).unwrap(),
        json!([])
    );

    // From now on a call is an event.
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = seen.clone();
    handle.listen(EVENT, move |e| {
        sink.lock().unwrap().push(e.payload().to_owned())
    });
    open::deliver(
        handle,
        DeepLink::Open {
            path: "/a/b".into(),
        },
    );
    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen, vec![r#"{"kind":"open","path":"/a/b"}"#.to_owned()]);
    assert_eq!(
        call(&window, "open_take_pending", json!({})).unwrap(),
        json!([])
    );

    // The parser command refuses what the core refuses.
    let err = call(
        &window,
        "open_parse_link",
        json!({ "link": "repotailor://clone?url=file:///x" }),
    )
    .unwrap_err();
    assert_eq!(err["kind"], "invalid");
}

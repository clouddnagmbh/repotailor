// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! W5-1: `features_enabled` through Tauri's IPC path and the app's capability on a mock runtime.
//! The gate is process-global, so one test installs it and asks before and after.

use std::sync::Arc;

use rpt_app::features::{FeatureGate, install_gate};
use rpt_desktop::features;
use serde_json::{Value, json};
use tauri::WebviewWindow;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;

struct Gate;

impl FeatureGate for Gate {
    fn enabled(&self, feature: &str) -> bool {
        feature == "on" || feature == "Bad"
    }
}

fn call(window: &WebviewWindow<tauri::test::MockRuntime>, args: Value) -> Result<Value, Value> {
    get_ipc_response(
        window,
        InvokeRequest {
            cmd: "features_enabled".into(),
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
fn the_command_answers_false_without_a_gate_and_the_gates_answer_with_one() {
    let app = mock_builder()
        .invoke_handler(tauri::generate_handler![features::features_enabled])
        .build(tauri::generate_context!())
        .unwrap();
    let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();

    assert_eq!(call(&window, json!({ "feature": "on" })).unwrap(), false);

    install_gate(Arc::new(Gate)).unwrap();
    assert_eq!(call(&window, json!({ "feature": "on" })).unwrap(), true);
    assert_eq!(call(&window, json!({ "feature": "off" })).unwrap(), false);
    // An invalid id is false even where the gate would say yes.
    assert_eq!(call(&window, json!({ "feature": "Bad" })).unwrap(), false);
}

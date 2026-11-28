// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// No console window next to the app on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    rpt_desktop::builder()
        .run(tauri::generate_context!())
        .expect("error while running the RepoTailor desktop app");
}

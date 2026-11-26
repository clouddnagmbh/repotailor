// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// No console window next to the app on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    gt_desktop::builder()
        .run(tauri::generate_context!())
        .expect("error while running the GitTailor desktop app");
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 7, strand D: "Open in RepoTailor" and `repotailor://` links (`rpt_app::open::OpenService`).
//!
//! Calls reach the app three ways: a second start (the single-instance plugin hands its command
//! line to the running app), the system's URL handler (macOS `RunEvent::Opened`, Windows and
//! Linux: the command line), and "Open with" / the folder entries (a folder as argument). All of
//! them end in [`deliver`] on the Rust side; the window never sees a plugin API. [`deliver`]
//! queues a call until the window has asked for the queue once (`open_take_pending`), after that
//! it sends the event `open://link`. A link only asks the window to show something: it opens a
//! tab or fills in the clone dialog, and starts no clone.
//!
//! Both commands are in `READ_ONLY`: a pending call is a queue of the app, not state of a
//! repository.

use rpt_app::AppError;
use rpt_app::open::{DeepLink, EVENT, OpenService as _, Opener, links_from_args, pending};
use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Emitter as _, Manager as _, Runtime};

/// Reads a `repotailor://` link without acting on it.
#[tauri::command]
pub fn open_parse_link(link: String) -> Result<DeepLink, AppError> {
    Opener.parse(&link)
}

/// The calls that arrived before the window listened; the queue is emptied.
#[tauri::command]
pub fn open_take_pending() -> Result<Vec<DeepLink>, AppError> {
    Opener.take_pending()
}

/// Hands one call to the window (or the queue) and brings the window forward.
pub fn deliver<R: Runtime>(app: &AppHandle<R>, link: DeepLink) {
    if let Some(link) = pending().deliver(link) {
        let _ = app.emit(EVENT, link);
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// A command line (no program name) from this start or from a second one: its links and folders.
pub fn handle_args<R: Runtime>(app: &AppHandle<R>, args: &[String], cwd: Option<&std::path::Path>) {
    for link in links_from_args(args, cwd) {
        deliver(app, link);
    }
}

/// The plugin for what the system hands over outside the command line (macOS: a URL or a folder
/// dropped on the icon or sent by the Finder service). It has no commands, so the window can call
/// nothing through it.
pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    tauri::plugin::Builder::<R>::new("rpt-open")
        .on_event(|app, event| {
            if let tauri::RunEvent::Opened { urls } = event {
                let args: Vec<String> = urls.iter().map(|u| u.to_string()).collect();
                handle_args(app, &args, None);
            }
        })
        .build()
}

/// Called from `setup`: what this very start was given (a link, "Open with" a folder).
pub fn setup<R: Runtime>(app: &AppHandle<R>) {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cwd = std::env::current_dir().ok();
    handle_args(app, &args, cwd.as_deref());
}

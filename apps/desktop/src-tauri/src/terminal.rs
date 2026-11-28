// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 7, strand A: the built-in terminal (`rpt_terminal::TerminalService`).
//! Every command acts on the active tab; names, argument names and types are those of the interface
//! commit.
//!
//! Undo classes: the five session commands and `terminal_settings` are in `READ_ONLY`;
//! `terminal_set_settings` (its key of `settings.json`) is `Inverse`. The terminal is the user's own shell in
//! the working tree; RepoTailor writes nothing through it, and what the user types there is
//! outside the operation log like any other terminal (docs/wellen/welle-7.md, decision 1). The
//! events ([`rpt_terminal::TerminalEvent`]) go out as `terminal://event`.

use rpt_app::AppError;
use rpt_app::workspace::TerminalSettings;
use rpt_terminal::{TerminalService as _, TerminalSession, TerminalSize, TerminalSpawn, Terminals};
use tauri::{Emitter, Manager, State};

use crate::repos::Workspace;
use crate::tabs::Tabs;

/// Called once from `builder()`'s setup: the sessions of this process are Tauri state.
pub fn setup<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let handle = app.clone();
    app.manage(Terminals::with_sink(move |event| {
        let _ = handle.emit(rpt_terminal::EVENT, event);
    }));
}

/// The choices of the terminal page from `<config>/settings.json`; `null` while nothing was
/// stored (the app then brings over what an older version kept in the window). Read-only.
#[tauri::command]
pub fn terminal_settings(ws: State<'_, Workspace>) -> Result<Option<TerminalSettings>, AppError> {
    TerminalSettings::load(ws.config_dir())
}

/// Stores the choices of the terminal page and answers what was stored. Writes only its key of
/// `settings.json` (undo class `Inverse`, like the other settings pages: setting it again).
#[tauri::command]
pub fn terminal_set_settings(
    settings: TerminalSettings,
    ws: State<'_, Workspace>,
) -> Result<TerminalSettings, AppError> {
    settings.save(ws.config_dir())
}

/// Starts the user's shell in the working tree of the active tab.
#[tauri::command]
pub fn terminal_spawn(
    shell: Option<String>,
    size: TerminalSize,
    tabs: State<'_, Tabs>,
    terminals: State<'_, Terminals>,
) -> Result<TerminalSession, AppError> {
    let worktree = tabs.active_path()?.to_string_lossy().into_owned();
    terminals.spawn(&TerminalSpawn {
        worktree,
        shell,
        size,
    })
}

/// The sessions of the working tree `worktree`, or of all with `None`.
#[tauri::command]
pub fn terminal_list(
    worktree: Option<String>,
    terminals: State<'_, Terminals>,
) -> Result<Vec<TerminalSession>, AppError> {
    terminals.list(worktree.as_deref())
}

/// `data` is base64.
#[tauri::command]
pub fn terminal_write(
    session: String,
    data: String,
    terminals: State<'_, Terminals>,
) -> Result<(), AppError> {
    terminals.write(&session, &data)
}

#[tauri::command]
pub fn terminal_resize(
    session: String,
    size: TerminalSize,
    terminals: State<'_, Terminals>,
) -> Result<(), AppError> {
    terminals.resize(&session, size)
}

#[tauri::command]
pub fn terminal_close(session: String, terminals: State<'_, Terminals>) -> Result<(), AppError> {
    terminals.close(&session)
}

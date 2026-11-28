// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 7, strand A: the built-in terminal (`gt_terminal::TerminalService`).
//! Every command acts on the active tab; names, argument names and types are those of the interface
//! commit.
//!
//! Undo classes: all five commands are in `READ_ONLY`. The terminal is the user's own shell in
//! the working tree; GitTailor writes nothing through it, and what the user types there is
//! outside the operation log like any other terminal (docs/wellen/welle-7.md, decision 1). The
//! events ([`gt_terminal::TerminalEvent`]) go out as `terminal://event`.

use gt_app::AppError;
use gt_terminal::{TerminalService as _, TerminalSession, TerminalSize, TerminalSpawn, Terminals};
use tauri::{Emitter, Manager, State};

use crate::tabs::Tabs;

/// Called once from `builder()`'s setup: the sessions of this process are Tauri state.
pub fn setup<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let handle = app.clone();
    app.manage(Terminals::with_sink(move |event| {
        let _ = handle.emit(gt_terminal::EVENT, event);
    }));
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

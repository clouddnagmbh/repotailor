// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! The built-in terminal (wave 7, strand A; interface): the user's own shell in a pseudo-terminal,
//! started in the working tree of a repository.
//!
//! The rules (docs/wellen/welle-7.md, decision 1):
//! - The shell is the user's (`$SHELL`; on Windows PowerShell or `ComSpec`), the working directory
//!   is the working tree, the environment is unchanged plus `GITTAILOR=1`.
//! - The terminal is the user's shell, not a GitTailor write: what the user types there is outside
//!   the operation log and the undo contract (like running `git` in any other terminal). GitTailor
//!   itself changes nothing through it.
//! - No network traffic of GitTailor. Several sessions per repository.
//! - After a command changes `.git` the app reloads ([`TerminalEvent::Changed`]), so the command
//!   line and the app agree (product principle 1).
//!
//! The PTY library is `portable-pty` (MIT; its tree passes `cargo deny`). Byte data travels as
//! base64 because a terminal's output is not always valid UTF-8.

use serde::{Deserialize, Serialize};

pub use gt_app::AppError;

/// Name of the Tauri event that carries [`TerminalEvent`]s.
pub const EVENT: &str = "terminal://event";
/// Set to `1` in the environment of every session.
pub const ENV_MARKER: &str = "GITTAILOR";
/// The size of a session when the request gives none.
pub const DEFAULT_SIZE: TerminalSize = TerminalSize { rows: 24, cols: 80 };

/// Rows and columns of the terminal grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalSize {
    pub rows: u16,
    pub cols: u16,
}

/// What `spawn` needs: where, and with which shell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalSpawn {
    /// Working tree the shell starts in (a tab id).
    pub worktree: String,
    /// Overrides the user's shell (the settings page "Terminal"); `None` = `$SHELL` or the
    /// platform default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<String>,
    pub size: TerminalSize,
}

/// One running or finished session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalSession {
    pub id: String,
    pub worktree: String,
    /// The program that runs (path or name).
    pub shell: String,
    pub size: TerminalSize,
    /// Start time, Unix seconds.
    pub started: i64,
    /// `None` while the shell runs, else its exit code (`-1` when it ended by a signal).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exited: Option<i32>,
}

/// What a session reports (Tauri event [`EVENT`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum TerminalEvent {
    /// Bytes the shell printed, base64.
    Output { session: String, data: String },
    /// The shell ended.
    Exit { session: String, code: i32 },
    /// `.git` of the session's working tree changed since the last report (debounced); the app
    /// reloads.
    Changed { session: String },
}

/// What the app calls (strand A). Sessions belong to the process; closing the app ends them.
pub trait TerminalService: Send + Sync {
    /// Starts a shell. Fails with `not-found` when the working tree does not exist.
    fn spawn(&self, request: &TerminalSpawn) -> Result<TerminalSession, AppError>;
    /// The sessions of a working tree, oldest first (all sessions without `worktree`).
    fn list(&self, worktree: Option<&str>) -> Result<Vec<TerminalSession>, AppError>;
    /// Sends keystrokes or pasted text (base64 bytes) to the session.
    fn write(&self, session: &str, data: &str) -> Result<(), AppError>;
    fn resize(&self, session: &str, size: TerminalSize) -> Result<(), AppError>;
    /// Ends the session (the shell gets a hang-up) and forgets it.
    fn close(&self, session: &str) -> Result<(), AppError>;
}

/// The PTY-backed service (body of strand A).
#[derive(Debug, Default)]
pub struct Terminals;

impl TerminalService for Terminals {
    fn spawn(&self, _request: &TerminalSpawn) -> Result<TerminalSession, AppError> {
        Err(AppError::coming(7, "A", "the terminal"))
    }
    fn list(&self, _worktree: Option<&str>) -> Result<Vec<TerminalSession>, AppError> {
        Ok(Vec::new())
    }
    fn write(&self, _session: &str, _data: &str) -> Result<(), AppError> {
        Err(AppError::coming(7, "A", "the terminal"))
    }
    fn resize(&self, _session: &str, _size: TerminalSize) -> Result<(), AppError> {
        Err(AppError::coming(7, "A", "the terminal"))
    }
    fn close(&self, _session: &str) -> Result<(), AppError> {
        Err(AppError::coming(7, "A", "the terminal"))
    }
}

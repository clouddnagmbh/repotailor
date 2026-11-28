// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The built-in terminal (wave 7, strand A; interface): the user's own shell in a pseudo-terminal,
//! started in the working tree of a repository.
//!
//! The rules (docs/wellen/welle-7.md, decision 1):
//! - The shell is the user's (`$SHELL`; on Windows PowerShell or `ComSpec`), the working directory
//!   is the working tree, the environment is unchanged plus `REPOTAILOR=1`.
//! - The terminal is the user's shell, not a RepoTailor write: what the user types there is outside
//!   the operation log and the undo contract (like running `git` in any other terminal). RepoTailor
//!   itself changes nothing through it.
//! - No network traffic of RepoTailor. Several sessions per repository.
//! - After a command changes `.git` the app reloads ([`TerminalEvent::Changed`]), so the command
//!   line and the app agree (product principle 1).
//!
//! The PTY library is `portable-pty` (MIT; its tree passes `cargo deny`). Byte data travels as
//! base64 because a terminal's output is not always valid UTF-8.

use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::{Deserialize, Serialize};

pub use rpt_app::AppError;

/// Name of the Tauri event that carries [`TerminalEvent`]s.
pub const EVENT: &str = "terminal://event";
/// Set to `1` in the environment of every session.
pub const ENV_MARKER: &str = "REPOTAILOR";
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

/// Where events go (the Tauri event [`EVENT`] in the app, a channel in tests).
pub type EventSink = Arc<dyn Fn(TerminalEvent) + Send + Sync>;

/// How long the output has to be quiet before `.git` is looked at (a command is over when its
/// prompt is printed and nothing follows).
const SETTLE: Duration = Duration::from_millis(150);
const POLL: Duration = Duration::from_millis(60);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn io_err(what: &str, e: impl std::fmt::Display) -> AppError {
    AppError::Io {
        message: format!("{what}: {e}"),
    }
}

struct Session {
    info: Mutex<TerminalSession>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    /// Set by `close`: the reader says nothing more and the watcher stops.
    closed: AtomicBool,
    /// The shell ended (reader at end of file).
    over: AtomicBool,
}

impl Session {
    fn kill(&self) {
        self.closed.store(true, Ordering::SeqCst);
        let _ = lock(&self.killer).kill();
    }
}

/// The PTY-backed service (strand A).
pub struct Terminals {
    sessions: Mutex<Vec<Arc<Session>>>,
    next: AtomicU64,
    sink: EventSink,
}

impl Default for Terminals {
    /// Without a sink: sessions run, their events are dropped.
    fn default() -> Self {
        Self::with_sink(|_| {})
    }
}

impl std::fmt::Debug for Terminals {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Terminals").finish_non_exhaustive()
    }
}

impl Drop for Terminals {
    fn drop(&mut self) {
        self.close_all();
    }
}

impl Terminals {
    pub fn with_sink(sink: impl Fn(TerminalEvent) + Send + Sync + 'static) -> Self {
        Terminals {
            sessions: Mutex::new(Vec::new()),
            next: AtomicU64::new(1),
            sink: Arc::new(sink),
        }
    }

    /// Ends every session (app exit).
    pub fn close_all(&self) {
        for s in lock(&self.sessions).drain(..) {
            s.kill();
        }
    }

    fn find(&self, id: &str) -> Result<Arc<Session>, AppError> {
        lock(&self.sessions)
            .iter()
            .find(|s| lock(&s.info).id == id)
            .cloned()
            .ok_or_else(|| AppError::not_found(format!("terminal session {id}")))
    }
}

/// The program and arguments for a session: the override, `$SHELL`, else the platform default.
pub fn shell_command(over: Option<&str>) -> (String, Vec<String>) {
    let program = over
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .or_else(|| {
            if cfg!(windows) {
                None
            } else {
                std::env::var("SHELL").ok().filter(|s| !s.is_empty())
            }
        })
        .unwrap_or_else(|| {
            if cfg!(windows) {
                "powershell.exe".to_string()
            } else {
                "/bin/sh".to_string()
            }
        });
    // A GUI app on macOS starts without the login environment (PATH of Homebrew and the like);
    // Terminal.app starts login shells, so does this.
    let name = Path::new(&program)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let args = if cfg!(target_os = "macos")
        && matches!(name, "zsh" | "bash" | "sh" | "fish")
        && over.is_none()
    {
        vec!["-l".to_string()]
    } else {
        Vec::new()
    };
    (program, args)
}

fn pty_size(size: TerminalSize) -> PtySize {
    PtySize {
        rows: size.rows.max(1),
        cols: size.cols.max(1),
        pixel_width: 0,
        pixel_height: 0,
    }
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl TerminalService for Terminals {
    fn spawn(&self, request: &TerminalSpawn) -> Result<TerminalSession, AppError> {
        let dir = PathBuf::from(&request.worktree);
        if !dir.is_dir() {
            return Err(AppError::not_found(format!(
                "working tree {}",
                request.worktree
            )));
        }
        let pair = native_pty_system()
            .openpty(pty_size(request.size))
            .map_err(|e| io_err("could not open a terminal", e))?;
        let (program, args) = shell_command(request.shell.as_deref());
        let mut cmd = CommandBuilder::new(&program);
        cmd.args(&args);
        cmd.cwd(&dir);
        cmd.env(ENV_MARKER, "1");
        if std::env::var_os("TERM").is_none_or(|t| t.is_empty()) {
            cmd.env("TERM", "xterm-256color");
        }
        let mut child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| io_err(&format!("could not start {program}"), e))?;
        drop(pair.slave);
        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| io_err("could not read the terminal", e))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| io_err("could not write to the terminal", e))?;

        let n = self.next.fetch_add(1, Ordering::SeqCst);
        let info = TerminalSession {
            id: format!("term-{n}"),
            worktree: request.worktree.clone(),
            shell: program,
            size: request.size,
            started: now_secs(),
            exited: None,
        };
        let id = info.id.clone();
        let session = Arc::new(Session {
            info: Mutex::new(info.clone()),
            master: Mutex::new(pair.master),
            writer: Mutex::new(writer),
            killer: Mutex::new(child.clone_killer()),
            closed: AtomicBool::new(false),
            over: AtomicBool::new(false),
        });
        lock(&self.sessions).push(Arc::clone(&session));

        // Last time output arrived and whether it was looked at since.
        let activity = Arc::new(Mutex::new((Instant::now(), false)));

        let sink = Arc::clone(&self.sink);
        let (s, act, sid) = (Arc::clone(&session), Arc::clone(&activity), id.clone());
        thread::spawn(move || {
            let mut reader = reader;
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        *lock(&act) = (Instant::now(), true);
                        if !s.closed.load(Ordering::SeqCst) {
                            sink(TerminalEvent::Output {
                                session: sid.clone(),
                                data: STANDARD.encode(&buf[..n]),
                            });
                        }
                    }
                }
            }
            let code = child.wait().map(|st| st.exit_code() as i32).unwrap_or(-1);
            lock(&s.info).exited = Some(code);
            s.over.store(true, Ordering::SeqCst);
            if !s.closed.load(Ordering::SeqCst) {
                sink(TerminalEvent::Exit { session: sid, code });
            }
        });

        // The watcher: once the output of a command has settled, did `.git` move?
        let sink = Arc::clone(&self.sink);
        let (s, sid) = (Arc::clone(&session), id);
        thread::spawn(move || {
            let mut last = fingerprint(&dir);
            loop {
                thread::sleep(POLL);
                if s.closed.load(Ordering::SeqCst) {
                    return;
                }
                let due = {
                    let mut a = lock(&activity);
                    let due = a.1 && a.0.elapsed() >= SETTLE;
                    if due {
                        a.1 = false;
                    }
                    due
                };
                if due {
                    let now = fingerprint(&dir);
                    if now != last {
                        last = now;
                        sink(TerminalEvent::Changed {
                            session: sid.clone(),
                        });
                    }
                }
                if s.over.load(Ordering::SeqCst) && !lock(&activity).1 {
                    return;
                }
            }
        });
        Ok(info)
    }

    fn list(&self, worktree: Option<&str>) -> Result<Vec<TerminalSession>, AppError> {
        Ok(lock(&self.sessions)
            .iter()
            .map(|s| lock(&s.info).clone())
            .filter(|i| worktree.is_none_or(|w| i.worktree == w))
            .collect())
    }

    fn write(&self, session: &str, data: &str) -> Result<(), AppError> {
        let bytes = STANDARD
            .decode(data)
            .map_err(|e| AppError::invalid(format!("terminal input is not base64: {e}")))?;
        let s = self.find(session)?;
        let mut w = lock(&s.writer);
        w.write_all(&bytes)
            .and_then(|()| w.flush())
            .map_err(|e| io_err("could not write to the terminal", e))
    }

    fn resize(&self, session: &str, size: TerminalSize) -> Result<(), AppError> {
        let s = self.find(session)?;
        lock(&s.master)
            .resize(pty_size(size))
            .map_err(|e| io_err("could not resize the terminal", e))?;
        lock(&s.info).size = size;
        Ok(())
    }

    fn close(&self, session: &str) -> Result<(), AppError> {
        let s = self.find(session)?;
        lock(&self.sessions).retain(|x| !Arc::ptr_eq(x, &s));
        s.kill();
        Ok(())
    }
}

/// What the app would see of the repository on the command line: `HEAD`, the index, the refs,
/// the state files of a running merge, rebase or cherry-pick. Never reads object contents.
fn fingerprint(worktree: &Path) -> u64 {
    let mut h = DefaultHasher::new();
    let (git_dir, common) = git_dirs(worktree);
    for name in [
        "HEAD",
        "index",
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-merge",
        "rebase-apply",
    ] {
        stamp(&mut h, &git_dir.join(name));
    }
    for name in ["packed-refs", "refs", "info/sparse-checkout"] {
        stamp(&mut h, &common.join(name));
    }
    h.finish()
}

fn git_dirs(worktree: &Path) -> (PathBuf, PathBuf) {
    let dot = worktree.join(".git");
    let git_dir = match fs::read_to_string(&dot) {
        Ok(text) if dot.is_file() => text
            .trim()
            .strip_prefix("gitdir:")
            .map(|p| worktree.join(p.trim()))
            .unwrap_or(dot),
        _ => dot,
    };
    let common = fs::read_to_string(git_dir.join("commondir"))
        .map(|c| git_dir.join(c.trim()))
        .unwrap_or_else(|_| git_dir.clone());
    (git_dir, common)
}

/// Adds the existence, size, modification time (and for `HEAD`-like small files the content) of
/// a path, recursively for folders, to the hash.
fn stamp(h: &mut DefaultHasher, path: &Path) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        0u8.hash(h);
        return;
    };
    meta.len().hash(h);
    meta.modified()
        .ok()
        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
        .hash(h);
    if meta.is_dir() {
        let mut entries: Vec<_> = fs::read_dir(path).into_iter().flatten().flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            e.file_name().hash(h);
            stamp(h, &e.path());
        }
    } else if meta.len() < 4096 {
        fs::read(path).unwrap_or_default().hash(h);
    }
}

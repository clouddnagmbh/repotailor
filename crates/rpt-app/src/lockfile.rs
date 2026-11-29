// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Lockfile conflicts solved by regenerating (wave 7, strand E; interface). A conflict in a
//! lockfile is not resolved line by line: the file is produced again from the manifest the merge
//! already settled.
//!
//! The rules (docs/wellen/welle-7.md, decision 5):
//! - The per-entry merger plugin stays the first attempt (`crate::plugins`); this is what the app
//!   offers for the conflicts it leaves.
//! - The command is shown first ([`RegeneratePlan`]) and runs only after the user confirmed it,
//!   as an argument list and never through a shell, in the folder of the lockfile, with a time
//!   limit ([`TIMEOUT`]). `.repotailor.yml` can replace the default command per lockfile
//!   ([`LockfileOverrides`], key `lockfiles`); because the user sees and confirms the exact
//!   command each time, it needs no separate trust step like the `hooks` section does.
//! - What is regenerated from what (decided in strand E): the merge of the manifest
//!   (`package.json`, `Cargo.toml` …) is what decides. The lockfile is first set to **ours** (the
//!   stage-2 version, or theirs when we deleted it) as a plain file without conflict markers, so
//!   the tool starts from versions that were already locked and changes only what the merged
//!   manifest needs, instead of resolving everything again; then the command runs; its result
//!   is the resolution and is staged. Hence the defaults are the *minimal* commands:
//!   `cargo update --workspace` (syncs `Cargo.lock` with the manifests, keeps every locked
//!   version; `cargo generate-lockfile` would throw them all away), `npm install
//!   --package-lock-only --ignore-scripts`, `pnpm install --lockfile-only --ignore-scripts`,
//!   `yarn install --mode update-lockfile` (Yarn 2+; Yarn 1 overrides it), `poetry lock`
//!   (Poetry 2), `composer update --minimal-changes --no-install --no-scripts --no-plugins`
//!   (Composer 2.7+), `bundle lock`.
//! - The result is the operation [`ACTION_REGENERATE`] (`undo::record`, class `Log`): the
//!   snapshot before it holds the conflicted file, undo brings it back byte for byte. When the
//!   command fails or the tool is missing nothing changes (the file keeps its conflict markers).
//! - No network use of RepoTailor itself; the user's tool may fetch packages, as it does on the
//!   command line.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::AppError;
use crate::oplog::OperationResult;

/// The operation-log tag of a regeneration.
pub const ACTION_REGENERATE: &str = "lockfile-regenerate";

/// The lockfiles RepoTailor knows, by the tool that writes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LockfileKind {
    /// `package-lock.json`.
    Npm,
    /// `Cargo.lock`.
    Cargo,
    /// `yarn.lock`.
    Yarn,
    /// `pnpm-lock.yaml`.
    Pnpm,
    /// `poetry.lock`.
    Poetry,
    /// `composer.lock`.
    Composer,
    /// `Gemfile.lock`.
    Bundler,
}

impl LockfileKind {
    pub const ALL: [LockfileKind; 7] = [
        Self::Npm,
        Self::Cargo,
        Self::Yarn,
        Self::Pnpm,
        Self::Poetry,
        Self::Composer,
        Self::Bundler,
    ];

    /// The file name (`package-lock.json`).
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Npm => "package-lock.json",
            Self::Cargo => "Cargo.lock",
            Self::Yarn => "yarn.lock",
            Self::Pnpm => "pnpm-lock.yaml",
            Self::Poetry => "poetry.lock",
            Self::Composer => "composer.lock",
            Self::Bundler => "Gemfile.lock",
        }
    }

    /// The kind of a file by its name (any folder), `None` for every other file.
    pub fn of(path: &str) -> Option<Self> {
        let name = path.rsplit('/').next().unwrap_or(path);
        Self::ALL.into_iter().find(|k| k.file_name() == name)
    }

    /// The command that writes the file again, as an argument list (the minimal command that keeps what
    /// is locked; see the module docs).
    pub fn default_command(self) -> &'static [&'static str] {
        match self {
            Self::Npm => &["npm", "install", "--package-lock-only", "--ignore-scripts"],
            Self::Cargo => &["cargo", "update", "--workspace"],
            Self::Yarn => &["yarn", "install", "--mode", "update-lockfile"],
            Self::Pnpm => &["pnpm", "install", "--lockfile-only", "--ignore-scripts"],
            Self::Poetry => &["poetry", "lock"],
            Self::Composer => &[
                "composer",
                "update",
                "--minimal-changes",
                "--no-install",
                "--no-scripts",
                "--no-plugins",
            ],
            Self::Bundler => &["bundle", "lock"],
        }
    }
}

/// What would run, shown before anything does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegeneratePlan {
    /// Repository-relative path with a leading `/` of the conflicted lockfile.
    pub path: String,
    pub kind: LockfileKind,
    /// The program and its arguments; never passed to a shell.
    pub command: Vec<String>,
    /// The working directory: the folder of the lockfile.
    pub cwd: String,
    /// The command comes from `.repotailor.yml`, not from the table of defaults.
    #[serde(default)]
    pub overridden: bool,
}

/// Commands that replace the defaults, by lockfile kind (the `.repotailor.yml` key `lockfiles`,
/// read by strand E in `team/parse.rs`; an optional key of schema 1).
pub type LockfileOverrides = BTreeMap<LockfileKind, Vec<String>>;

/// What the app, the CLI and the MCP server (read part) call (strand E).
pub trait LockfileService: Send + Sync {
    /// The lockfiles that are in conflict now, each with its plan; empty without a merge or a
    /// rebase that stopped on one.
    fn conflicted(&self, worktree: &Path) -> Result<Vec<RegeneratePlan>, AppError>;
    /// The plan for `path` (refused when it is not a conflicted lockfile).
    fn plan(&self, worktree: &Path, path: &str) -> Result<RegeneratePlan, AppError>;
    /// Runs `plan` (the one `plan` answered, confirmed by the user) as the operation
    /// [`ACTION_REGENERATE`]; marks the file resolved only when the command succeeded.
    fn regenerate(
        &self,
        worktree: &Path,
        plan: &RegeneratePlan,
    ) -> Result<OperationResult, AppError>;
}

/// The longest a regeneration may take (resolving can fetch package metadata).
pub const TIMEOUT: Duration = Duration::from_secs(600);
/// How much of the command's output is kept (the end of it).
const KEEP_OUTPUT: usize = 16 * 1024;

/// The Tauri event that carries the output of a running regeneration ([`LockfileOutput`]).
pub const OUTPUT_EVENT: &str = "lockfile://output";

/// A piece of the command's output while it runs ([`OUTPUT_EVENT`]): whole lines in the order
/// they were printed (standard output and error merged), masked like every text that leaves the
/// core. A line that never ends is sent when the command ends or after 4 KiB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockfileOutput {
    /// Repository-relative path of the lockfile being regenerated (`RegeneratePlan.path`).
    pub path: String,
    pub data: String,
}

/// Receives the masked pieces of output while the command runs.
pub type OutputSink = Arc<dyn Fn(&str) + Send + Sync>;

/// The lockfile service.
#[derive(Debug, Default, Clone, Copy)]
pub struct Lockfiles;

/// A repository path with a leading `/`, without `.` or `..`.
fn clean(path: &str) -> Result<String, AppError> {
    let p = path.replace('\\', "/");
    let rel = p.trim_start_matches('/');
    if rel.is_empty()
        || rel
            .split('/')
            .any(|c| c.is_empty() || c == "." || c == "..")
    {
        return Err(AppError::invalid(format!(
            "{path} is not a path in the repository"
        )));
    }
    Ok(format!("/{rel}"))
}

fn folder(path: &str) -> String {
    match path.rfind('/') {
        Some(0) | None => "/".to_owned(),
        Some(i) => path[..i].to_owned(),
    }
}

fn plan_of(worktree: &Path, path: &str) -> Result<RegeneratePlan, AppError> {
    let kind = LockfileKind::of(path)
        .ok_or_else(|| AppError::invalid(format!("{path} is not a lockfile RepoTailor knows")))?;
    let overrides = crate::team::lockfile_overrides(worktree);
    let (command, overridden) = match overrides.get(&kind) {
        Some(c) if !c.is_empty() => (c.clone(), true),
        _ => (
            kind.default_command()
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            false,
        ),
    };
    Ok(RegeneratePlan {
        path: path.to_owned(),
        kind,
        command,
        cwd: folder(path),
        overridden,
    })
}

/// The conflicted lockfiles (repository paths with a leading `/`), from the index stages.
fn conflicted_paths(worktree: &Path) -> Result<Vec<String>, AppError> {
    let status = crate::git::open(worktree)?.status()?;
    let mut out: Vec<String> = status
        .files
        .iter()
        .filter(|f| f.state == tk_git_types::GitFileState::Conflicted)
        .map(|f| format!("/{}", f.path.trim_start_matches('/')))
        .filter(|p| LockfileKind::of(p).is_some())
        .collect();
    out.sort();
    Ok(out)
}

impl LockfileService for Lockfiles {
    fn conflicted(&self, worktree: &Path) -> Result<Vec<RegeneratePlan>, AppError> {
        conflicted_paths(worktree)?
            .iter()
            .map(|p| plan_of(worktree, p))
            .collect()
    }

    fn plan(&self, worktree: &Path, path: &str) -> Result<RegeneratePlan, AppError> {
        let path = clean(path)?;
        if !conflicted_paths(worktree)?.contains(&path) {
            return Err(AppError::invalid(format!(
                "{path} is not a lockfile with a conflict, so there is nothing to regenerate"
            )));
        }
        plan_of(worktree, &path)
    }

    fn regenerate(
        &self,
        worktree: &Path,
        plan: &RegeneratePlan,
    ) -> Result<OperationResult, AppError> {
        regenerate(worktree, plan, TIMEOUT, None)
    }
}

impl Lockfiles {
    /// [`LockfileService::regenerate`] that hands the output to `on_output` while the command
    /// runs: whole lines, in print order, masked (scanner findings, secrets of the environment
    /// and of the keychain). The result, its message and the kept tail are the same as without.
    pub fn regenerate_with(
        &self,
        worktree: &Path,
        plan: &RegeneratePlan,
        on_output: OutputSink,
    ) -> Result<OperationResult, AppError> {
        regenerate(worktree, plan, TIMEOUT, Some(on_output))
    }
}

fn regenerate(
    worktree: &Path,
    plan: &RegeneratePlan,
    timeout: Duration,
    on_output: Option<OutputSink>,
) -> Result<OperationResult, AppError> {
    let masker = crate::mask::masker(worktree);
    // Only a command RepoTailor would plan itself runs: the plan the caller sends is checked
    // against a fresh one (so a changed `.repotailor.yml` or a forged request is refused).
    let fresh = Lockfiles.plan(worktree, &plan.path)?;
    if fresh != *plan {
        return Err(AppError::invalid(format!(
            "The command for {} is not the one that was planned any more. Plan it again and confirm it.",
            fresh.path
        )));
    }
    if crate::undo::operation_log().is_none() {
        return Err(AppError::unsupported(
            "The operation log is not available, so a lockfile cannot be regenerated safely.",
        ));
    }
    let repo = crate::git::open(worktree)?;
    let root = repo.workdir().to_owned();
    let rel = plan.path.trim_start_matches('/').to_owned();
    let file = root.join(&rel);
    let cwd = root.join(plan.cwd.trim_start_matches('/'));
    let sides = repo.conflict(&plan.path)?;
    let start = sides
        .ours
        .clone()
        .or_else(|| sides.theirs.clone())
        .ok_or_else(|| AppError::invalid(format!("neither side has {}", plan.path)))?;
    let command = plan.command.join(" ");
    let original = std::fs::read(&file).ok();
    let restore = |what: &Option<Vec<u8>>| match what {
        Some(bytes) => {
            let _ = std::fs::write(&file, bytes);
        }
        None => {
            let _ = std::fs::remove_file(&file);
        }
    };
    let failed = |why: String, output: &str| {
        restore(&original);
        let output = masker.text(output);
        let mut message =
            format!("`{command}` did not regenerate {rel}: {why}. The file is as it was.");
        if !output.trim().is_empty() {
            message.push_str("\n\n");
            message.push_str(output.trim_end());
        }
        AppError::Git { message }
    };
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&file, start)?;
    let sink: Option<OutputSink> = on_output.map(|out| {
        let masker = masker.clone();
        Arc::new(move |piece: &str| out(&masker.text(piece))) as OutputSink
    });
    let ran = match run_command(&plan.command, &cwd, timeout, sink) {
        Ok(r) => r,
        Err(why) => return Err(failed(why, "")),
    };
    let result = std::fs::read(&file);
    if let Some(why) = ran.problem() {
        return Err(failed(why, &ran.output));
    }
    let Ok(result) = result else {
        return Err(failed(format!("{rel} is no longer there"), &ran.output));
    };
    let Ok(text) = String::from_utf8(result) else {
        return Err(failed(
            "the result is not text, which RepoTailor cannot take yet".into(),
            &ran.output,
        ));
    };
    if has_markers(&text) {
        return Err(failed(
            "conflict markers are still in the file".into(),
            &ran.output,
        ));
    }
    // The working file goes back to the conflicted one first, so the operation (and its undo)
    // starts from what the user had.
    restore(&original);
    let summary = format!("Regenerated {rel} with `{command}`");
    let (_, operation) = crate::undo::record(
        worktree,
        ACTION_REGENERATE,
        &summary,
        None,
        |rec| {
            let (_, entry) = repo.record(ACTION_REGENERATE, &summary, true, |r| {
                r.resolve_text(&plan.path, &text)
            })?;
            rec.step(entry.as_ref())
        },
        |_| summary.clone(),
    )?;
    let operation = operation.ok_or_else(|| AppError::Git {
        message: "the lockfile was regenerated but not logged".into(),
    })?;
    let mut message = format!("{summary}. It is staged as the resolution.");
    if !ran.output.trim().is_empty() {
        message.push_str("\n\n");
        message.push_str(masker.text(&ran.output).trim_end());
    }
    Ok(OperationResult {
        message,
        operation,
        reload: true,
        outcome: None,
    })
}

fn has_markers(text: &str) -> bool {
    text.lines()
        .any(|l| l.starts_with("<<<<<<< ") || l.starts_with(">>>>>>> ") || l == "=======")
}

// ---- running the command -------------------------------------------------------------------------

#[derive(Debug)]
struct Ran {
    /// `None`: the process was stopped (timeout) or has no exit code.
    code: Option<i32>,
    timed_out: bool,
    /// The time limit it ran under.
    limit: Duration,
    /// Standard output and error in the order they were written, the end of it.
    output: String,
}

impl Ran {
    fn problem(&self) -> Option<String> {
        if self.timed_out {
            return Some(format!(
                "it did not finish within {} seconds",
                self.limit.as_secs()
            ));
        }
        match self.code {
            Some(0) => None,
            Some(c) => Some(format!("it ended with exit code {c}")),
            None => Some("it was stopped".to_owned()),
        }
    }
}

/// Where a GUI app on macOS finds the package managers (it does not inherit the shell's `PATH`).
fn search_path() -> std::ffi::OsString {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if cfg!(target_os = "macos") {
        let mut extra = vec![
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ];
        if let Some(home) = std::env::var_os("HOME") {
            extra.push(PathBuf::from(home).join(".cargo/bin"));
        }
        for d in extra {
            if !dirs.contains(&d) {
                dirs.push(d);
            }
        }
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

/// The program as the process would find it; on Windows also `npm.cmd`, `yarn.cmd` …
fn resolve(program: &str, path: &std::ffi::OsStr) -> PathBuf {
    let p = Path::new(program);
    if p.components().count() > 1 {
        return p.to_owned();
    }
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
            .split(';')
            .map(str::to_owned)
            .collect()
    } else {
        vec![String::new()]
    };
    for dir in std::env::split_paths(path) {
        for ext in &exts {
            let candidate = dir.join(format!("{program}{ext}"));
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    p.to_owned()
}

fn run_command(
    command: &[String],
    cwd: &Path,
    timeout: Duration,
    live: Option<OutputSink>,
) -> Result<Ran, String> {
    use std::io::Read as _;
    use std::sync::{Arc, Mutex};

    let (program, args) = command.split_first().ok_or("the command is empty")?;
    let path = search_path();
    let (mut reader, writer) = std::io::pipe().map_err(|e| format!("no pipe: {e}"))?;
    let writer2 = writer.try_clone().map_err(|e| format!("no pipe: {e}"))?;
    let mut cmd = std::process::Command::new(resolve(program, &path));
    cmd.args(args)
        .current_dir(cwd)
        .env("PATH", &path)
        .stdin(Stdio::null())
        .stdout(writer)
        .stderr(writer2);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("the program {program} could not be started: {e}"))?;
    // The command holds the only writers now.
    drop(cmd);
    let buffer = Arc::new(Mutex::new(Vec::<u8>::new()));
    let sink = Arc::clone(&buffer);
    let thread = std::thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        // Bytes of a line that has not ended yet.
        let mut pending: Vec<u8> = Vec::new();
        while let Ok(n) = reader.read(&mut chunk) {
            if n == 0 {
                break;
            }
            if let Some(live) = &live {
                pending.extend_from_slice(&chunk[..n]);
                let cut = pending
                    .iter()
                    .rposition(|b| *b == b'\n' || *b == b'\r')
                    .map(|i| i + 1)
                    .or((pending.len() >= 4096).then_some(pending.len()));
                if let Some(cut) = cut {
                    let piece: Vec<u8> = pending.drain(..cut).collect();
                    live(&String::from_utf8_lossy(&piece));
                }
            }
            let mut b = sink.lock().unwrap_or_else(|e| e.into_inner());
            b.extend_from_slice(&chunk[..n]);
            if b.len() > KEEP_OUTPUT * 2 {
                let cut = b.len() - KEEP_OUTPUT;
                b.drain(..cut);
            }
        }
        if let Some(live) = &live
            && !pending.is_empty()
        {
            live(&String::from_utf8_lossy(&pending));
        }
    });
    let started = Instant::now();
    let (code, timed_out) = loop {
        match child.try_wait() {
            Ok(Some(status)) => break (status.code(), false),
            Ok(None) if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                break (None, true);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(format!("waiting for {program} failed: {e}")),
        }
    };
    // A grandchild may keep the pipe open; the output so far is enough then.
    let until = Instant::now() + Duration::from_secs(2);
    while !thread.is_finished() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    let bytes = buffer.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let tail = &bytes[bytes.len().saturating_sub(KEEP_OUTPUT)..];
    Ok(Ran {
        code,
        timed_out,
        limit: timeout,
        output: String::from_utf8_lossy(tail).into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_are_found_by_file_name_in_any_folder() {
        assert_eq!(
            LockfileKind::of("/web/package-lock.json"),
            Some(LockfileKind::Npm)
        );
        assert_eq!(LockfileKind::of("Cargo.lock"), Some(LockfileKind::Cargo));
        assert_eq!(LockfileKind::of("/a/Cargo.toml"), None);
        for kind in LockfileKind::ALL {
            assert_eq!(LockfileKind::of(kind.file_name()), Some(kind));
            assert!(!kind.default_command().is_empty());
        }
    }

    #[test]
    fn paths_are_cleaned_and_folders_named() {
        assert_eq!(clean("package-lock.json").unwrap(), "/package-lock.json");
        assert!(clean("/web/../x").is_err());
        assert!(clean("").is_err() && clean("/").is_err());
        assert_eq!(folder("/package-lock.json"), "/");
        assert_eq!(folder("/web/app/yarn.lock"), "/web/app");
    }

    #[cfg(unix)]
    #[test]
    fn the_runner_captures_output_in_order_and_ends_slow_commands() {
        let dir = std::env::temp_dir();
        let sh = |s: &str| vec!["sh".to_owned(), "-c".into(), s.into()];
        let r = run_command(
            &sh("echo one; echo two >&2; echo three; exit 4"),
            &dir,
            TIMEOUT,
            None,
        )
        .unwrap();
        assert_eq!((r.code, r.timed_out), (Some(4), false));
        assert_eq!(r.output, "one\ntwo\nthree\n");
        assert_eq!(r.problem().unwrap(), "it ended with exit code 4");
        let r = run_command(&sh("sleep 30"), &dir, Duration::from_millis(200), None).unwrap();
        assert!(r.timed_out && r.problem().unwrap().contains("did not finish"));
        let e = run_command(&["no-such-program-gt7".to_owned()], &dir, TIMEOUT, None).unwrap_err();
        assert!(e.contains("could not be started"), "{e}");
        // A long output keeps its end.
        let r = run_command(&sh("seq 1 50000"), &dir, TIMEOUT, None).unwrap();
        assert!(r.output.ends_with("50000\n") && r.output.len() <= KEEP_OUTPUT + 8);
    }
}

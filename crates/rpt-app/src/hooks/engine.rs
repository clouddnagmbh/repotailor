// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Running one hook the way `git` runs it, the registry of runs, and the [`HookService`].

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::{
    ExternalTool, HookEnvironment, HookInfo, HookName, HookOutput, HookRun, HookService, KEEP_RUNS,
    MAX_OUTPUT, OpenTarget, shell, tools,
};
use crate::AppError;
use crate::oplog::OperationResult;

// ---- registry ---------------------------------------------------------------------------------

struct Live {
    cancelled: AtomicBool,
    pid: u32,
}

#[derive(Default)]
struct Registry {
    runs: HashMap<PathBuf, VecDeque<HookRun>>,
    live: HashMap<String, (PathBuf, Arc<Live>)>,
    skip: HashSet<PathBuf>,
    heads: HashMap<PathBuf, String>,
}

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(Mutex::default);
static COUNTER: AtomicU64 = AtomicU64::new(0);

type Sink = Arc<dyn Fn(&HookOutput) + Send + Sync>;
static SINK: RwLock<Option<Sink>> = RwLock::new(None);

fn registry() -> std::sync::MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where live output lines go (the desktop app emits the Tauri event [`super::OUTPUT_EVENT`]).
pub fn set_output_sink(sink: impl Fn(&HookOutput) + Send + Sync + 'static) {
    *SINK.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(sink));
}

fn emit(line: HookOutput) {
    let sink = SINK.read().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(sink) = sink {
        sink(&line);
    }
}

fn key(worktree: &Path) -> PathBuf {
    std::fs::canonicalize(worktree).unwrap_or_else(|_| worktree.to_owned())
}

pub(super) fn take_skip(worktree: &Path) -> bool {
    registry().skip.remove(&key(worktree))
}

pub(super) fn remember_head(worktree: &Path, head: Option<String>) {
    let mut r = registry();
    match head {
        Some(h) => r.heads.insert(key(worktree), h),
        None => r.heads.remove(&key(worktree)),
    };
}

pub(super) fn recall_head(worktree: &Path) -> Option<String> {
    registry().heads.remove(&key(worktree))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

// ---- where hooks live ---------------------------------------------------------------------------

/// A working tree as hooks see it.
pub(super) struct Ctx {
    pub worktree: PathBuf,
    /// The per-worktree git dir (`.git`, or `.git/worktrees/<name>`).
    pub git_dir: PathBuf,
    pub hooks_dir: PathBuf,
    pub shell: Option<PathBuf>,
    windows: bool,
}

fn git_dirs(worktree: &Path) -> (PathBuf, PathBuf) {
    let dot = worktree.join(".git");
    let git_dir = if dot.is_file() {
        std::fs::read_to_string(&dot)
            .ok()
            .and_then(|t| {
                t.trim()
                    .strip_prefix("gitdir:")
                    .map(|p| p.trim().to_owned())
            })
            .map(|p| {
                let p = PathBuf::from(p);
                if p.is_absolute() { p } else { worktree.join(p) }
            })
            .unwrap_or(dot)
    } else {
        dot
    };
    let common = std::fs::read_to_string(git_dir.join("commondir"))
        .ok()
        .map(|t| {
            let p = PathBuf::from(t.trim());
            if p.is_absolute() { p } else { git_dir.join(p) }
        })
        .unwrap_or_else(|| git_dir.clone());
    (git_dir, common)
}

/// `~/…` the way Git expands paths in the configuration.
fn expand_home(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(path)
}

impl Ctx {
    pub fn open(worktree: &Path) -> Result<Self, AppError> {
        let repo = crate::git::open(worktree)?;
        let root = repo.workdir().to_owned();
        let (git_dir, common) = git_dirs(&root);
        let hooks_dir = match repo.config_value("core.hooksPath") {
            Some(p) if !p.trim().is_empty() => {
                let p = expand_home(p.trim());
                // Relative to where hooks run: the root of the working tree.
                if p.is_absolute() { p } else { root.join(p) }
            }
            _ => common.join("hooks"),
        };
        Ok(Self {
            worktree: root,
            git_dir,
            hooks_dir,
            shell: shell::this_machine(),
            windows: cfg!(windows),
        })
    }

    /// For tests of the Windows rule on any machine.
    #[cfg(test)]
    pub fn for_windows(mut self, shell: Option<PathBuf>) -> Self {
        self.windows = true;
        self.shell = shell;
        self
    }

    pub fn hook_path(&self, name: HookName) -> PathBuf {
        self.hooks_dir.join(name.file())
    }

    /// The hook exists as a Git hook or as a trusted hook of `.repotailor.yml`.
    pub fn exists(&self, name: HookName) -> bool {
        self.git_hook_exists(name) || !crate::team::hooks(&self.worktree, name.file()).is_empty()
    }

    /// The hook file exists and could run (executable bit on Unix; any script on Windows).
    fn git_hook_exists(&self, name: HookName) -> bool {
        let path = self.hook_path(name);
        let Ok(meta) = std::fs::metadata(&path) else {
            return false;
        };
        if !meta.is_file() {
            return false;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if !self.windows {
                return meta.permissions().mode() & 0o111 != 0;
            }
        }
        true
    }

    pub fn any(&self, names: &[HookName]) -> bool {
        names.iter().any(|n| self.exists(*n))
    }

    /// `GIT_INDEX_FILE` as `git` hands it to commit and merge hooks.
    pub fn index_file(&self) -> String {
        let dot_git = self.worktree.join(".git");
        if self.git_dir == dot_git {
            ".git/index".into()
        } else {
            self.git_dir.join("index").to_string_lossy().into_owned()
        }
    }

    /// The hooks that exist and need a shell that is missing, in plain words.
    pub fn problem(&self) -> Option<String> {
        if !self.windows || self.shell.is_some() {
            return None;
        }
        let names: Vec<&str> = HookName::ALL
            .iter()
            .filter(|n| self.exists(**n))
            .map(|n| n.file())
            .collect();
        (!names.is_empty()).then(|| shell::problem_text(&names))
    }

    fn command(&self, path: &Path) -> Command {
        match (&self.shell, self.windows) {
            (Some(sh), true) => {
                let mut c = Command::new(sh);
                c.arg(path);
                c
            }
            _ => Command::new(path),
        }
    }
}

// ---- running one hook ---------------------------------------------------------------------------

/// What one hook run needs besides the hook itself.
pub(super) struct Spec<'a> {
    pub name: HookName,
    pub args: Vec<String>,
    pub stdin: Option<Vec<u8>>,
    pub env: Vec<(String, String)>,
    /// The action it belongs to (the kit's tag).
    pub action: &'a str,
}

fn kill_tree(pid: u32) {
    #[cfg(windows)]
    let _ = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    #[cfg(not(windows))]
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn spawn(
    ctx: &Ctx,
    spec: &Spec<'_>,
    path: &Path,
    out: &std::io::PipeWriter,
) -> std::io::Result<std::process::Child> {
    // One pipe for both streams: what the hook prints comes in the order it printed it.
    let build = |mut c: Command| {
        c.args(&spec.args)
            .current_dir(&ctx.worktree)
            .env("GIT_PREFIX", "")
            .stdin(if spec.stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(out.try_clone().map_or_else(|_| Stdio::null(), Stdio::from))
            .stderr(out.try_clone().map_or_else(|_| Stdio::null(), Stdio::from));
        for (k, v) in &spec.env {
            c.env(k, v);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            c.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        c
    };
    match build(ctx.command(path)).spawn() {
        // A script without a `#!` line: `git` hands it to the shell.
        #[cfg(unix)]
        Err(e) if e.raw_os_error() == Some(8) => {
            let mut c = Command::new("/bin/sh");
            c.arg(path);
            build(c).spawn()
        }
        other => other,
    }
}

enum Line {
    Out(String),
    Err(String),
}

fn pump(source: impl std::io::Read + Send + 'static, tx: mpsc::Sender<Line>, stderr: bool) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(source);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let text = String::from_utf8_lossy(&buf)
                        .trim_end_matches(['\n', '\r'])
                        .to_owned();
                    let line = if stderr {
                        Line::Err(text)
                    } else {
                        Line::Out(text)
                    };
                    if tx.send(line).is_err() {
                        break;
                    }
                }
            }
        }
    });
}

/// Runs the hook `spec.name` of `ctx` and waits for it; `None` when there is no such hook.
/// An error only when it cannot be started at all.
pub(super) fn run(ctx: &Ctx, spec: &Spec<'_>) -> Result<Option<HookRun>, AppError> {
    if !ctx.exists(spec.name) {
        return Ok(None);
    }
    if let Some(problem) = ctx.problem() {
        return Err(AppError::unsupported(problem));
    }
    // Git's own hook first; then the trusted hooks of `.repotailor.yml` (wave 4, strand D), which
    // run as one script and only when the first one did not fail.
    let mut last = None;
    if ctx.git_hook_exists(spec.name) {
        let r = run_file(ctx, spec, &ctx.hook_path(spec.name))?;
        if !r.succeeded() {
            return Ok(Some(r));
        }
        last = Some(r);
    }
    if let Some(script) = crate::team::hook_script(&ctx.worktree, spec.name.file())? {
        last = Some(run_file(ctx, spec, &script)?);
    }
    Ok(last)
}

/// Runs the hook file `path` and waits for it. An error only when it cannot be started at all.
fn run_file(ctx: &Ctx, spec: &Spec<'_>, path: &Path) -> Result<HookRun, AppError> {
    let path = path.to_path_buf();
    let (reader, writer) = std::io::pipe()?;
    let mut child = spawn(ctx, spec, &path, &writer).map_err(|e| AppError::Io {
        message: format!("the {} hook could not be started: {e}", spec.name.file()),
    })?;
    let id = format!("h{}-{}", now_ms(), COUNTER.fetch_add(1, Ordering::Relaxed));
    let live = Arc::new(Live {
        cancelled: AtomicBool::new(false),
        pid: child.id(),
    });
    let started = now_ms();
    let wt = key(&ctx.worktree);
    let mut run = HookRun {
        id: id.clone(),
        name: spec.name,
        started,
        duration_ms: 0,
        exit_code: None,
        output: String::new(),
        action: spec.action.to_owned(),
        cancelled: false,
    };
    {
        let mut r = registry();
        r.live.insert(id.clone(), (wt.clone(), live.clone()));
        let list = r.runs.entry(wt.clone()).or_default();
        list.push_front(run.clone());
        list.truncate(KEEP_RUNS);
    }

    if let (Some(bytes), Some(mut stdin)) = (spec.stdin.clone(), child.stdin.take()) {
        std::thread::spawn(move || {
            let _ = stdin.write_all(&bytes);
        });
    }
    drop(writer);
    let (tx, rx) = mpsc::channel();
    pump(reader, tx, false);

    let clock = Instant::now();
    let mut output = String::new();
    let mut cut = false;
    let mut status = None;
    let mut exited_at: Option<Instant> = None;
    let mut killed = false;
    loop {
        if live.cancelled.load(Ordering::Relaxed) && !killed {
            killed = true;
            kill_tree(live.pid);
            let _ = child.kill();
        }
        match rx.recv_timeout(Duration::from_millis(40)) {
            Ok(line) => {
                let (text, stderr) = match line {
                    Line::Out(t) => (t, false),
                    Line::Err(t) => (t, true),
                };
                if output.len() + text.len() < MAX_OUTPUT {
                    output.push_str(&text);
                    output.push('\n');
                } else if !cut {
                    cut = true;
                    output.push_str("… (output cut)\n");
                }
                emit(HookOutput {
                    run: id.clone(),
                    line: text,
                    stderr,
                });
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if status.is_none() {
                    status = child.wait().ok();
                }
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if status.is_none() {
                    status = child.try_wait().ok().flatten();
                    if status.is_some() {
                        exited_at = Some(Instant::now());
                    }
                }
                // A background child can hold the pipes open; the hook itself has ended.
                if exited_at.is_some_and(|t| t.elapsed() > Duration::from_millis(300)) {
                    break;
                }
                if killed && clock.elapsed() > Duration::from_secs(1) && status.is_none() {
                    status = child.wait().ok();
                    break;
                }
            }
        }
    }
    let cancelled = live.cancelled.load(Ordering::Relaxed);
    run.duration_ms = clock.elapsed().as_millis() as u64;
    run.exit_code = if cancelled {
        None
    } else {
        status.and_then(|s| s.code())
    };
    run.cancelled = cancelled;
    run.output = output;
    {
        let mut r = registry();
        r.live.remove(&id);
        if let Some(slot) = r
            .runs
            .get_mut(&wt)
            .and_then(|l| l.iter_mut().find(|x| x.id == id))
        {
            *slot = run.clone();
        }
    }
    Ok(run)
}

impl HookRun {
    pub fn succeeded(&self) -> bool {
        self.exit_code == Some(0) && !self.cancelled
    }
}

// ---- the service --------------------------------------------------------------------------------

/// The [`HookService`] of the app, the CLI and the MCP server (state lives in the process).
#[derive(Debug, Clone, Copy, Default)]
pub struct Hooks;

impl HookService for Hooks {
    fn environment(&self, worktree: &Path) -> Result<HookEnvironment, AppError> {
        let ctx = Ctx::open(worktree)?;
        Ok(HookEnvironment {
            hooks_path: ctx.hooks_dir.to_string_lossy().into_owned(),
            shell: ctx
                .shell
                .as_ref()
                .filter(|_| ctx.windows)
                .map(|p| p.to_string_lossy().into_owned()),
            problem: ctx.problem(),
        })
    }

    fn list(&self, worktree: &Path) -> Result<Vec<HookInfo>, AppError> {
        let ctx = Ctx::open(worktree)?;
        Ok(HookName::ALL
            .into_iter()
            .filter(|n| ctx.hook_path(*n).is_file())
            .map(|name| HookInfo {
                name,
                path: ctx.hook_path(name).to_string_lossy().into_owned(),
                runnable: ctx.exists(name) && (!ctx.windows || ctx.shell.is_some()),
            })
            .collect())
    }

    fn runs(&self, worktree: &Path) -> Result<Vec<HookRun>, AppError> {
        Ok(registry()
            .runs
            .get(&key(worktree))
            .map(|l| l.iter().cloned().collect())
            .unwrap_or_default())
    }

    fn cancel(&self, worktree: &Path, run: &str) -> Result<(), AppError> {
        let live = {
            let r = registry();
            match r.live.get(run) {
                Some((wt, live)) if *wt == key(worktree) => live.clone(),
                _ => return Err(AppError::not_found(format!("no hook is running as {run}"))),
            }
        };
        live.cancelled.store(true, Ordering::Relaxed);
        kill_tree(live.pid);
        Ok(())
    }

    fn skip_next(&self, worktree: &Path, skip: bool) -> Result<bool, AppError> {
        let mut r = registry();
        if skip {
            r.skip.insert(key(worktree));
        } else {
            r.skip.remove(&key(worktree));
        }
        Ok(r.skip.contains(&key(worktree)))
    }

    fn tools(&self, worktree: &Path) -> Result<Vec<ExternalTool>, AppError> {
        tools::list(worktree)
    }

    fn diff(
        &self,
        worktree: &Path,
        path: &str,
        from: Option<&str>,
        tool: Option<&str>,
    ) -> Result<(), AppError> {
        tools::diff(worktree, path, from, tool)
    }

    fn merge(
        &self,
        worktree: &Path,
        path: &str,
        tool: Option<&str>,
    ) -> Result<OperationResult, AppError> {
        tools::merge(worktree, path, tool)
    }

    fn open(
        &self,
        worktree: &Path,
        target: OpenTarget,
        path: Option<&str>,
    ) -> Result<(), AppError> {
        tools::open(worktree, target, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn without_a_shell_on_windows_the_hooks_are_named() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let run = |args: &[&str]| {
            assert!(
                Command::new("git")
                    .args(args)
                    .current_dir(dir.path())
                    .status()
                    .unwrap()
                    .success()
            )
        };
        run(&["init", "-q"]);
        let hook = dir.path().join(".git/hooks/pre-commit");
        std::fs::write(&hook, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        let ctx = Ctx::open(dir.path()).unwrap();
        assert_eq!(ctx.problem(), None);
        let ctx = ctx.for_windows(None);
        let hint = ctx.problem().unwrap();
        assert!(
            hint.contains("pre-commit") && hint.contains("Git for Windows"),
            "{hint}"
        );
        // A hook that needs the shell stops its action instead of being skipped silently.
        let spec = Spec {
            name: HookName::PreCommit,
            args: vec![],
            stdin: None,
            env: vec![],
            action: "commit",
        };
        assert!(run_hook(&ctx, &spec).is_err());
        let ctx = ctx.for_windows(Some(PathBuf::from("/bin/sh")));
        assert_eq!(ctx.problem(), None);
    }

    fn run_hook(ctx: &Ctx, spec: &Spec<'_>) -> Result<Option<HookRun>, AppError> {
        run(ctx, spec)
    }
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! External diff and merge tools (`diff.tool`, `merge.tool`, `difftool.<t>.cmd`,
//! `mergetool.<t>.cmd`, the well-known tools) and "open in Terminal, Finder, Explorer, editor".
//! A tool command is what `git difftool` and `git mergetool` run: a shell command with `$LOCAL`,
//! `$REMOTE`, `$BASE` and `$MERGED` in its environment.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use super::{ExternalTool, OpenTarget, ToolKind, shell};
use crate::AppError;
use crate::oplog::OperationResult;

/// A well-known tool: the program, and the command for diff and merge (`None`: only one of them).
struct Known {
    name: &'static str,
    program: &'static str,
    diff: Option<&'static str>,
    merge: Option<&'static str>,
}

const KNOWN: &[Known] = &[
    Known {
        name: "opendiff",
        program: "opendiff",
        diff: Some(r#"opendiff "$LOCAL" "$REMOTE" | cat"#),
        merge: Some(r#"opendiff "$LOCAL" "$REMOTE" -ancestor "$BASE" -merge "$MERGED" | cat"#),
    },
    Known {
        name: "ksdiff",
        program: "ksdiff",
        diff: Some(r#"ksdiff --wait "$LOCAL" "$REMOTE""#),
        merge: Some(r#"ksdiff --merge --output "$MERGED" --base "$BASE" -- "$LOCAL" "$REMOTE""#),
    },
    Known {
        name: "bc",
        program: "bcomp",
        diff: Some(r#"bcomp "$LOCAL" "$REMOTE""#),
        merge: Some(r#"bcomp "$LOCAL" "$REMOTE" "$BASE" -mergeoutput="$MERGED""#),
    },
    Known {
        name: "vscode",
        program: "code",
        diff: Some(r#"code --wait --diff "$LOCAL" "$REMOTE""#),
        merge: Some(r#"code --wait --merge "$REMOTE" "$LOCAL" "$BASE" "$MERGED""#),
    },
    Known {
        name: "meld",
        program: "meld",
        diff: Some(r#"meld "$LOCAL" "$REMOTE""#),
        merge: Some(r#"meld "$LOCAL" "$MERGED" "$REMOTE" --output "$MERGED""#),
    },
    Known {
        name: "kdiff3",
        program: "kdiff3",
        diff: Some(r#"kdiff3 "$LOCAL" "$REMOTE""#),
        merge: Some(r#"kdiff3 --auto -o "$MERGED" "$BASE" "$LOCAL" "$REMOTE""#),
    },
    Known {
        name: "p4merge",
        program: "p4merge",
        diff: Some(r#"p4merge "$LOCAL" "$REMOTE""#),
        merge: Some(r#"p4merge "$BASE" "$LOCAL" "$REMOTE" "$MERGED""#),
    },
    Known {
        name: "araxis",
        program: "araxis",
        diff: Some(r#"araxis -wait -2 "$LOCAL" "$REMOTE""#),
        merge: Some(r#"araxis -wait -3 -title1:"Base" "$BASE" "$LOCAL" "$REMOTE" "$MERGED""#),
    },
];

fn on_path(program: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|d| {
        d.join(program).is_file() || (cfg!(windows) && d.join(format!("{program}.exe")).is_file())
    })
}

/// The configuration of the repository as `git` sees it (local, global, system).
struct Config {
    repo: tk_git::Repo,
    git: gix::Repository,
}

impl Config {
    fn open(worktree: &Path) -> Result<Self, AppError> {
        let repo = crate::git::open(worktree)?;
        let git = gix::open(repo.workdir()).map_err(|e| AppError::Git {
            message: e.to_string(),
        })?;
        Ok(Self { repo, git })
    }

    fn value(&self, key: &str) -> Option<String> {
        self.repo.config_value(key)
    }

    /// The subsection names of `section` (`difftool.<name>.cmd` → `name`) that have `cmd`.
    fn custom(&self, section: &str) -> Vec<(String, String)> {
        let snapshot = self.git.config_snapshot();
        let mut out = Vec::new();
        for s in snapshot
            .plumbing()
            .sections_by_name(section)
            .into_iter()
            .flatten()
        {
            let (Some(name), Some(cmd)) = (s.header().subsection_name(), s.value("cmd")) else {
                continue;
            };
            let (name, cmd) = (name.to_string(), cmd.to_string());
            if !out.iter().any(|(n, _): &(String, String)| *n == name) {
                out.push((name, cmd));
            }
        }
        out
    }

    fn command(&self, kind: ToolKind, name: &str) -> Option<String> {
        let section = match kind {
            ToolKind::Diff => "difftool",
            ToolKind::Merge => "mergetool",
        };
        if let Some(cmd) = self.value(&format!("{section}.{name}.cmd")) {
            return Some(cmd);
        }
        KNOWN.iter().find(|k| k.name == name).and_then(|k| {
            match kind {
                ToolKind::Diff => k.diff,
                ToolKind::Merge => k.merge,
            }
            .map(str::to_owned)
        })
    }
}

pub(super) fn list(worktree: &Path) -> Result<Vec<ExternalTool>, AppError> {
    let cfg = Config::open(worktree)?;
    let mut out = Vec::new();
    for (kind, setting, section) in [
        (ToolKind::Diff, "diff.tool", "difftool"),
        (ToolKind::Merge, "merge.tool", "mergetool"),
    ] {
        let configured = cfg.value(setting);
        let mut names: Vec<(String, String)> = cfg.custom(section);
        for k in KNOWN {
            let command = match kind {
                ToolKind::Diff => k.diff,
                ToolKind::Merge => k.merge,
            };
            let is_configured = configured.as_deref() == Some(k.name);
            if let Some(command) = command
                && !names.iter().any(|(n, _)| n == k.name)
                && (is_configured || on_path(k.program))
            {
                names.push((k.name.to_owned(), command.to_owned()));
            }
        }
        // The configured tool even when its command is unknown here: the user chose it.
        if let Some(c) = &configured
            && !names.iter().any(|(n, _)| n == c)
        {
            names.push((c.clone(), String::new()));
        }
        names.sort_by(|a, b| {
            let first = |n: &str| configured.as_deref() != Some(n);
            (first(&a.0), &a.0).cmp(&(first(&b.0), &b.0))
        });
        for (name, command) in names {
            out.push(ExternalTool {
                kind,
                configured: configured.as_deref() == Some(name.as_str()),
                name,
                command,
            });
        }
    }
    Ok(out)
}

/// A path of the repository (`/dir/file`) as a relative one, with nothing that could leave it.
fn relative(path: &str) -> Result<&str, AppError> {
    let rel = path.trim_start_matches('/');
    let bad = rel.is_empty()
        || Path::new(rel).is_absolute()
        || rel.contains('\\')
        || rel.split('/').any(|c| c == ".." || c.is_empty());
    if bad {
        return Err(AppError::invalid(format!(
            "{path} is not a path in the repository"
        )));
    }
    Ok(rel)
}

fn resolve(cfg: &Config, kind: ToolKind, tool: Option<&str>) -> Result<(String, String), AppError> {
    let (setting, word) = match kind {
        ToolKind::Diff => ("diff.tool", "diff"),
        ToolKind::Merge => ("merge.tool", "merge"),
    };
    let name = tool
        .map(str::to_owned)
        .or_else(|| cfg.value(setting))
        .ok_or_else(|| {
            AppError::invalid(format!(
                "No {word} tool is set. Choose one in the settings or set `{setting}` in your Git configuration."
            ))
        })?;
    let command = cfg.command(kind, &name).ok_or_else(|| {
        AppError::invalid(format!(
            "RepoTailor does not know the {word} tool \"{name}\". Set `{}tool.{name}.cmd` in your Git configuration.",
            word
        ))
    })?;
    Ok((name, command))
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A folder for the files a tool gets, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, AppError> {
        let dir = std::env::temp_dir().join(format!(
            "repotailor-tool-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    /// `<stem>_<role>.<ext>` like the temporary files of `git mergetool`.
    fn file(&self, rel: &str, role: &str, bytes: &[u8]) -> Result<PathBuf, AppError> {
        let p = Path::new(rel);
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
        let name = match p.extension().and_then(|e| e.to_str()) {
            Some(ext) => format!("{stem}_{role}.{ext}"),
            None => format!("{stem}_{role}"),
        };
        let path = self.0.join(name);
        std::fs::write(&path, bytes)?;
        Ok(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn shell_command(cmd: &str, cwd: &Path, env: &[(&str, &Path)]) -> Result<Command, AppError> {
    let sh = shell::command_shell().ok_or_else(|| {
        AppError::unsupported(
            "External tools need a Unix shell and none was found. Install Git for Windows (git-scm.com) or put sh.exe on your PATH.",
        )
    })?;
    let mut c = Command::new(sh);
    c.arg("-c").arg(cmd).current_dir(cwd);
    for (k, v) in env {
        c.env(k, v);
    }
    c.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    Ok(c)
}

pub(super) fn diff(
    worktree: &Path,
    path: &str,
    from: Option<&str>,
    tool: Option<&str>,
) -> Result<(), AppError> {
    let rel = relative(path)?;
    let cfg = Config::open(worktree)?;
    let (name, cmd) = resolve(&cfg, ToolKind::Diff, tool)?;
    let root = cfg.repo.workdir().to_owned();
    let rev = cfg.repo.rev_parse(from.unwrap_or("HEAD")).ok();
    let old = match rev {
        Some(oid) => cfg.repo.file_at(&oid, rel)?.unwrap_or_default(),
        None => Vec::new(),
    };
    let scratch = Scratch::new()?;
    let local = scratch.file(rel, "LOCAL", &old)?;
    let remote = root.join(rel);
    let remote = if remote.is_file() {
        remote
    } else {
        scratch.file(rel, "REMOTE", &[])?
    };
    let mut child = shell_command(
        &cmd,
        &root,
        &[("LOCAL", &local), ("REMOTE", &remote), ("MERGED", &remote)],
    )?
    .spawn()
    .map_err(|e| AppError::Io {
        message: format!("the diff tool {name} could not be started: {e}"),
    })?;
    // The tool may stay open as long as the user likes; its files go when it ends.
    std::thread::spawn(move || {
        let _ = child.wait();
        drop(scratch);
    });
    Ok(())
}

fn has_markers(text: &str) -> bool {
    text.lines()
        .any(|l| l.starts_with("<<<<<<< ") || l.starts_with(">>>>>>> ") || l == "=======")
}

pub(super) fn merge(
    worktree: &Path,
    path: &str,
    tool: Option<&str>,
) -> Result<OperationResult, AppError> {
    let rel = relative(path)?;
    let cfg = Config::open(worktree)?;
    let (name, cmd) = resolve(&cfg, ToolKind::Merge, tool)?;
    let trust = cfg
        .value(&format!("mergetool.{name}.trustExitCode"))
        .is_some_and(|v| matches!(v.trim(), "true" | "yes" | "on" | "1"));
    if crate::undo::operation_log().is_none() {
        return Err(AppError::unsupported(
            "The operation log is not available, so a merge tool cannot be used safely.",
        ));
    }
    let root = cfg.repo.workdir().to_owned();
    let sides = cfg.repo.conflict(path)?;
    let merged = root.join(rel);
    let original = std::fs::read(&merged).ok();
    let scratch = Scratch::new()?;
    let local = scratch.file(rel, "LOCAL", sides.ours.as_deref().unwrap_or("").as_bytes())?;
    let remote = scratch.file(
        rel,
        "REMOTE",
        sides.theirs.as_deref().unwrap_or("").as_bytes(),
    )?;
    let base = scratch.file(rel, "BASE", sides.base.as_deref().unwrap_or("").as_bytes())?;
    if original.is_none() {
        // A side deleted the file: the tool gets the other side's content to start from.
        if let Some(parent) = merged.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let start = sides
            .ours
            .as_ref()
            .or(sides.theirs.as_ref())
            .cloned()
            .unwrap_or_default();
        std::fs::write(&merged, start)?;
    }
    let before = std::fs::read(&merged)?;
    let restore = |what: &Option<Vec<u8>>| match what {
        Some(bytes) => {
            let _ = std::fs::write(&merged, bytes);
        }
        None => {
            let _ = std::fs::remove_file(&merged);
        }
    };
    let out = shell_command(
        &cmd,
        &root,
        &[
            ("LOCAL", &local),
            ("REMOTE", &remote),
            ("BASE", &base),
            ("MERGED", &merged),
        ],
    )?
    .output()
    .map_err(|e| AppError::Io {
        message: format!("the merge tool {name} could not be started: {e}"),
    });
    let out = match out {
        Ok(o) => o,
        Err(e) => {
            restore(&original);
            return Err(e);
        }
    };
    let result = std::fs::read(&merged).unwrap_or_default();
    let failed = |why: &str| {
        restore(&original);
        AppError::Git {
            message: format!(
                "The merge tool {name} did not resolve {rel}: {why}. The file is as it was."
            ),
        }
    };
    if !out.status.success() {
        let code = out
            .status
            .code()
            .map_or("stopped".to_owned(), |c| format!("exit code {c}"));
        return Err(failed(&code));
    }
    if !trust && result == before {
        return Err(failed("it was not saved"));
    }
    let text = String::from_utf8(result)
        .map_err(|_| failed("the result is not text, which RepoTailor cannot take yet"))?;
    if has_markers(&text) {
        return Err(failed("conflict markers are still in the file"));
    }
    // The working file goes back to the conflicted one first, so the operation (and its undo)
    // starts from what the user had.
    restore(&original);
    let summary = format!("Resolved {rel} with {name}");
    let (_, operation) = crate::undo::record(
        worktree,
        "merge-tool",
        &summary,
        None,
        |rec| {
            let (_, entry) = cfg.repo.record("merge-tool", &summary, true, |r| {
                r.resolve_text(path, &text)
            })?;
            rec.step(entry.as_ref())
        },
        |_| summary.clone(),
    )?;
    let operation = operation.ok_or_else(|| AppError::Git {
        message: "the resolution was made but not logged".into(),
    })?;
    Ok(OperationResult {
        message: summary,
        operation,
        reload: true,
        outcome: None,
    })
}

// ---- open in ... --------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Windows,
    Other,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(windows) {
            Self::Windows
        } else {
            Self::Other
        }
    }
}

/// How to open something: a program with arguments, or a shell command (a configured editor).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    Program(String, Vec<String>),
    /// Run with `sh -c`, the file or folder in `$RPT_FILE`.
    Shell(String),
}

/// The command that opens `target` for `dir` (the repository) and `file` (a file in it, or
/// `None`); `editor` is the configured editor command.
pub fn launch(
    platform: Platform,
    target: OpenTarget,
    dir: &Path,
    file: Option<&Path>,
    editor: Option<&str>,
) -> Launch {
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let prog = |p: &str, a: Vec<String>| Launch::Program(p.to_owned(), a);
    match (target, platform) {
        (OpenTarget::Terminal, Platform::Mac) => {
            prog("open", vec!["-a".into(), "Terminal".into(), s(dir)])
        }
        (OpenTarget::Terminal, Platform::Windows) => prog(
            "cmd",
            vec![
                "/C".into(),
                "start".into(),
                String::new(),
                "/D".into(),
                s(dir),
                "cmd.exe".into(),
            ],
        ),
        (OpenTarget::Terminal, Platform::Other) => prog(
            "x-terminal-emulator",
            vec![format!("--working-directory={}", s(dir))],
        ),
        (OpenTarget::Folder, Platform::Mac) => match file {
            Some(f) => prog("open", vec!["-R".into(), s(f)]),
            None => prog("open", vec![s(dir)]),
        },
        (OpenTarget::Folder, Platform::Windows) => match file {
            Some(f) => prog("explorer", vec![format!("/select,{}", s(f))]),
            None => prog("explorer", vec![s(dir)]),
        },
        (OpenTarget::Folder, Platform::Other) => prog(
            "xdg-open",
            vec![s(file.and_then(Path::parent).unwrap_or(dir))],
        ),
        (OpenTarget::Editor, platform) => match (editor, platform) {
            (Some(e), _) if !e.trim().is_empty() => {
                Launch::Shell(format!("{} \"$RPT_FILE\"", e.trim()))
            }
            (_, Platform::Mac) => prog("open", vec!["-t".into(), s(file.unwrap_or(dir))]),
            (_, Platform::Windows) => prog("notepad", vec![s(file.unwrap_or(dir))]),
            (_, Platform::Other) => prog("xdg-open", vec![s(file.unwrap_or(dir))]),
        },
    }
}

pub(super) fn open(
    worktree: &Path,
    target: OpenTarget,
    path: Option<&str>,
) -> Result<(), AppError> {
    let cfg = Config::open(worktree)?;
    let root = cfg.repo.workdir().to_owned();
    let file = path
        .map(|p| relative(p).map(|r| root.join(r)))
        .transpose()?;
    let editor = cfg
        .value("core.editor")
        .or_else(|| std::env::var("VISUAL").ok())
        .or_else(|| std::env::var("EDITOR").ok());
    let how = launch(
        Platform::current(),
        target,
        &root,
        file.as_deref(),
        editor.as_deref(),
    );
    let mut cmd = match &how {
        Launch::Program(p, a) => {
            let mut c = Command::new(p);
            c.args(a);
            c
        }
        Launch::Shell(line) => {
            let mut c = shell_command(
                line,
                &root,
                &[("RPT_FILE", file.as_deref().unwrap_or(&root))],
            )?;
            c.stderr(Stdio::null());
            c
        }
    };
    cmd.current_dir(&root)
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| AppError::Io {
        message: format!("could not open it: {e}"),
    })?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The `sh` that runs hook scripts and tool commands on Windows: the one of Git for Windows,
//! else one on `PATH`. On macOS and Linux the `#!` line of the hook decides and no shell is
//! looked for (tool commands use `/bin/sh`).

use std::path::{Path, PathBuf};

/// What the search looks at; the tests hand in a fake machine.
pub struct ShellSearch<'a> {
    pub windows: bool,
    pub env: &'a dyn Fn(&str) -> Option<String>,
    pub exists: &'a dyn Fn(&Path) -> bool,
}

/// Where Git for Windows keeps its `sh.exe`, relative to its install folder.
const IN_INSTALL: [&[&str]; 2] = [&["bin", "sh.exe"], &["usr", "bin", "sh.exe"]];

fn join(base: PathBuf, parts: &[&str]) -> PathBuf {
    parts.iter().fold(base, |p, part| p.join(part))
}

/// The shell for hook scripts: `None` on Unix (the `#!` line decides) and on Windows without
/// Git for Windows or any `sh` on `PATH`.
pub fn find_shell(search: &ShellSearch<'_>) -> Option<PathBuf> {
    if !search.windows {
        return None;
    }
    let mut installs: Vec<PathBuf> = Vec::new();
    for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        if let Some(dir) = (search.env)(var) {
            installs.push(PathBuf::from(dir).join("Git"));
        }
    }
    if let Some(dir) = (search.env)("LOCALAPPDATA") {
        installs.push(PathBuf::from(dir).join("Programs").join("Git"));
    }
    // `git.exe` on PATH lives in `Git\cmd` or `Git\mingw64\bin`; the install folder is above.
    let path = (search.env)("PATH").unwrap_or_default();
    let folders: Vec<PathBuf> = std::env::split_paths(&path).collect();
    for folder in &folders {
        if (search.exists)(&folder.join("git.exe")) {
            for up in [1, 2] {
                if let Some(root) = folder.ancestors().nth(up) {
                    installs.push(root.to_owned());
                }
            }
        }
    }
    for root in installs {
        for tail in IN_INSTALL {
            let candidate = join(root.clone(), tail);
            if (search.exists)(&candidate) {
                return Some(candidate);
            }
        }
    }
    for folder in folders {
        for name in ["sh.exe", "sh"] {
            let candidate = folder.join(name);
            if (search.exists)(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

/// [`find_shell`] on this machine.
pub(super) fn this_machine() -> Option<PathBuf> {
    find_shell(&ShellSearch {
        windows: cfg!(windows),
        env: &|k| std::env::var(k).ok(),
        exists: &|p| p.is_file(),
    })
}

/// The shell for tool commands (`sh -c`): `/bin/sh` on Unix, the found one on Windows.
pub(super) fn command_shell() -> Option<PathBuf> {
    if cfg!(windows) {
        this_machine()
    } else {
        Some(PathBuf::from("/bin/sh"))
    }
}

/// The plain-words hint when hooks cannot run for want of a shell.
pub(super) fn problem_text(hooks: &[&str]) -> String {
    format!(
        "These hooks need a Unix shell to run, and none was found: {}. Install Git for Windows (git-scm.com) or put sh.exe on your PATH; until then they do not run and the actions they guard stop.",
        hooks.join(", ")
    )
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Fixtures of the time machine tests (strand A): repositories built with real `git`, and what
//! real `git` sees of them (the witness; the code under test never runs it).

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

/// `git` with no global or system configuration and a test identity.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = run(dir, args);
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

pub fn run(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org")
        .output()
        .expect("git is installed")
}

pub fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

pub fn read(dir: &Path, rel: &str) -> String {
    std::fs::read_to_string(dir.join(rel)).unwrap()
}

pub struct Fixture {
    _tmp: tempfile::TempDir,
    pub dir: PathBuf,
}

/// A repository with one commit on `main`: `a.txt`, `dir/b.txt`, `gone.txt`, `run.sh`,
/// `.gitignore` (`*.log`), and its identity in `.git/config`.
pub fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tk_git::canonical(tmp.path()).unwrap().join("repo");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "Ada"]);
    git(&dir, &["config", "user.email", "ada@example.org"]);
    git(&dir, &["config", "core.autocrlf", "false"]);
    write(&dir, ".gitignore", "*.log\n");
    write(&dir, "a.txt", "a\n");
    write(&dir, "dir/b.txt", "b\n");
    write(&dir, "gone.txt", "gone\n");
    write(&dir, "run.sh", "#!/bin/sh\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "init"]);
    Fixture { _tmp: tmp, dir }
}

/// `git for-each-ref` without RepoTailor's own refs.
pub fn for_each_ref(dir: &Path) -> String {
    git(dir, &["for-each-ref", "--format=%(objectname) %(refname)"])
        .lines()
        .filter(|l| !l.contains(" refs/repotailor/"))
        .map(|l| format!("{l}\n"))
        .collect()
}

/// What `git` shows of the state (undo invariant 2 without stash and config): refs, `HEAD`,
/// the index with stages, status with untracked files, the bytes and executable bit of every
/// working file and symbolic link (ignored files included: they must never be touched).
pub fn seen(dir: &Path) -> String {
    let head = std::fs::read_to_string(git_dir(dir).join("HEAD")).unwrap();
    format!(
        "refs:\n{}HEAD: {head}index:\n{}status:\n{}files:\n{}",
        for_each_ref(dir),
        git(dir, &["ls-files", "-s"]),
        git(dir, &["status", "--porcelain=v2", "--untracked-files=all"]),
        disk(dir)
    )
}

/// The Git folder of a working tree (`.git`, or what a `.git` file points to).
pub fn git_dir(dir: &Path) -> PathBuf {
    let p = git(dir, &["rev-parse", "--git-dir"]);
    let p = PathBuf::from(p.trim());
    if p.is_absolute() { p } else { dir.join(p) }
}

pub fn disk(dir: &Path) -> String {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            if e.file_name() == ".git" {
                continue;
            }
            let p = e.path();
            let md = std::fs::symlink_metadata(&p).unwrap();
            let rel = p.strip_prefix(dir).unwrap().to_string_lossy().into_owned();
            if md.is_symlink() {
                out.push(format!("{rel} -> {:?}\n", std::fs::read_link(&p).unwrap()));
            } else if md.is_dir() {
                stack.push(p);
            } else {
                out.push(format!(
                    "{rel} {} {:?}\n",
                    exec(&md),
                    String::from_utf8_lossy(&std::fs::read(&p).unwrap())
                ));
            }
        }
    }
    out.sort();
    out.concat()
}

#[cfg(unix)]
fn exec(md: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    md.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn exec(_md: &std::fs::Metadata) -> bool {
    false
}

#[cfg(unix)]
pub fn chmod_x(path: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(not(unix))]
pub fn chmod_x(_path: &Path) {}

/// Every file of the Git folder outside the object store, `refs/repotailor/` and `repotailor/`,
/// with its bytes: what a snapshot must not change.
pub fn git_files_outside_own(dir: &Path) -> String {
    let root = git_dir(dir);
    let mut out = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            let p = e.path();
            let rel = p
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel == "objects" || rel == "refs/repotailor" || rel == "repotailor" {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(format!("{rel} {:?}\n", std::fs::read(&p).unwrap()));
            }
        }
    }
    out.sort();
    out.concat()
}

/// `git fsck` reports nothing (no missing or broken objects).
pub fn fsck_clean(dir: &Path) {
    let out = run(dir, &["fsck", "--no-dangling", "--no-progress"]);
    assert!(
        out.status.success() && out.stdout.is_empty(),
        "git fsck: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

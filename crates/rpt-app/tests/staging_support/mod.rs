// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Shared by the staging tests: a fixture repository built with real `git` (the comparison tool
//! of the tests, never needed by the app), copies of it, and helpers to read what `git` sees.

#![allow(dead_code)]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use tk_git_types::index::{GitHunkSelection, GitPatch, GitPatchSide};
use tk_git_types::{DiffLineKind, GitDiff};

pub fn git_bytes(dir: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org")
        .output()
        .expect("git is installed");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

pub fn git(dir: &Path, args: &[&str]) -> String {
    String::from_utf8_lossy(&git_bytes(dir, args)).into_owned()
}

pub fn write(dir: &Path, rel: &str, bytes: impl AsRef<[u8]>) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

pub fn read(dir: &Path, rel: &str) -> Vec<u8> {
    std::fs::read(dir.join(rel)).unwrap()
}

/// A repository with one commit holding `files`.
pub fn repo(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    git(dir, &["init", "-q", "-b", "main"]);
    for (path, bytes) in files {
        write(dir, path, bytes);
    }
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", "init"]);
    tmp
}

/// A copy of the whole repository (working tree and `.git`), so `git` can act on its own.
pub fn copy_of(dir: &Path) -> tempfile::TempDir {
    let to = tempfile::tempdir().unwrap();
    let status = Command::new("cp")
        .arg("-R")
        .arg(format!("{}/.", dir.display()))
        .arg(to.path())
        .status()
        .unwrap();
    assert!(status.success());
    to
}

/// What the index holds, as `git` lists it: mode, blob id and path of every entry.
pub fn index_state(dir: &Path) -> String {
    git(dir, &["ls-files", "--stage"])
}

/// The index and the working tree of a repository, for "nothing changed" checks.
pub fn snapshot(dir: &Path) -> (Vec<u8>, Vec<(PathBuf, Vec<u8>)>) {
    let index = std::fs::read(dir.join(".git/index")).unwrap_or_default();
    let mut files = Vec::new();
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();
        entries.sort_by_key(|e| e.path());
        for e in entries {
            let p = e.path();
            if p.file_name().is_some_and(|n| n == ".git") {
                continue;
            }
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.push((
                    p.strip_prefix(root).unwrap().to_owned(),
                    std::fs::read(&p).unwrap(),
                ));
            }
        }
    }
    walk(dir, dir, &mut files);
    (index, files)
}

pub fn git_apply(dir: &Path, patch: &str, args: &[&str]) {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(dir)
        .arg("apply")
        .args(args)
        .arg("--unidiff-zero")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(patch.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "git apply {args:?}: {}\n{patch}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The diff text `git` prints for `path` (`cached`: HEAD against the index), cut into the file
/// header and its hunks, so a test can keep the hunks it wants.
pub fn git_hunks(dir: &Path, path: &str, cached: bool) -> (String, Vec<String>) {
    let mut args = vec!["diff", "--no-color"];
    if cached {
        args.push("--cached");
    }
    args.extend(["--", path]);
    let text = git(dir, &args);
    let mut parts = text.split("\n@@ ");
    let header = parts.next().unwrap().to_owned() + "\n";
    let hunks = parts
        .map(|h| format!("@@ {h}"))
        .map(|h| if h.ends_with('\n') { h } else { h + "\n" })
        .collect();
    (header, hunks)
}

/// A unified diff of `diff` with only the chosen lines (hunk, lines; `None`: all), as `git add -p`
/// writes an edited hunk: unchosen removals become context, unchosen additions are dropped.
/// `reverse`: for the staged side, the patch is meant for `git apply --cached -R`, so unchosen
/// additions are context and unchosen removals are dropped.
pub fn patch_text(diff: &GitDiff, choose: &[(usize, Option<Vec<usize>>)], reverse: bool) -> String {
    let mut choose = choose.to_vec();
    choose.sort_by_key(|(h, _)| *h);
    let mut out = format!("--- a/{0}\n+++ b/{0}\n", diff.path.trim_start_matches('/'));
    for (h, lines) in &choose {
        let hunk = &diff.hunks[*h];
        let chosen = |i: usize| lines.as_ref().is_none_or(|l| l.contains(&i));
        let mut body = String::new();
        let (mut old, mut new) = (0, 0);
        for (i, line) in hunk.lines.iter().enumerate() {
            match line.kind {
                DiffLineKind::Context => {
                    body.push_str(&format!(" {}\n", line.text));
                    old += 1;
                    new += 1;
                }
                DiffLineKind::Removed if chosen(i) => {
                    body.push_str(&format!("-{}\n", line.text));
                    old += 1;
                }
                DiffLineKind::Removed if reverse => {}
                DiffLineKind::Removed => {
                    body.push_str(&format!(" {}\n", line.text));
                    old += 1;
                    new += 1;
                }
                DiffLineKind::Added if chosen(i) => {
                    body.push_str(&format!("+{}\n", line.text));
                    new += 1;
                }
                DiffLineKind::Added if reverse => {
                    body.push_str(&format!(" {}\n", line.text));
                    old += 1;
                    new += 1;
                }
                DiffLineKind::Added => {}
            }
        }
        out.push_str(&format!(
            "@@ -{},{} +{},{} @@\n{body}",
            hunk.old_start, old, hunk.new_start, new
        ));
    }
    out
}

/// The `GitPatch` a view would send for `choose` on `diff`.
pub fn selection(
    diff: &tk_git_types::index::GitIndexDiff,
    path: &str,
    choose: &[(u32, Option<Vec<u32>>)],
) -> GitPatch {
    GitPatch {
        path: path.to_owned(),
        side: diff.side,
        old: diff.old.clone(),
        new: diff.new.clone(),
        hunks: choose
            .iter()
            .map(|(hunk, lines)| GitHunkSelection {
                hunk: *hunk,
                lines: lines.clone(),
            })
            .collect(),
    }
}

pub const SIDE_UNSTAGED: GitPatchSide = GitPatchSide::Unstaged;
pub const SIDE_STAGED: GitPatchSide = GitPatchSide::Staged;

/// Twenty numbered lines: edits at the start, the middle and the end make three hunks.
pub fn numbered(n: u32) -> String {
    (1..=n).map(|i| format!("line {i}\n")).collect()
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 8, "Back" (B-1 to B-4): the previous branch of a worktree is what `git checkout -` goes
//! to (the `checkout: moving from X to Y` entries of the HEAD reflog, also those the app writes),
//! and going back is the normal switch operation with undo. Real `git` builds the repositories
//! and is the witness.

mod undo_support;

use std::path::{Path, PathBuf};

use rpt_app::back::{self, PreviousBranch};
use rpt_app::sync::Writer;
use tk_git::NoCredentials;
use undo_support::{git, log, witness, write};

fn writer() -> Writer<'static> {
    Writer {
        profiles: None,
        committed: None,
        signer: None,
        credentials: &NoCredentials,
        identity: None,
        unsaved: false,
    }
}

/// `main` with two commits, and branches `a` and `b` at the first one.
fn repo() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tk_git::canonical(tmp.path()).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "Ada"]);
    git(&dir, &["config", "user.email", "ada@example.org"]);
    write(&dir, "a.txt", "one\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "first"]);
    git(&dir, &["branch", "a"]);
    git(&dir, &["branch", "b"]);
    write(&dir, "a.txt", "one\ntwo\n");
    git(&dir, &["commit", "-q", "-am", "second"]);
    (tmp, dir)
}

/// Where `HEAD` is: the branch name, or the commit id when detached.
fn head(dir: &Path) -> String {
    let out = undo_support::git_out(dir, &["symbolic-ref", "-q", "--short", "HEAD"]);
    if out.status.success() {
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    } else {
        git(dir, &["rev-parse", "HEAD"])
    }
}

fn names(p: Option<PreviousBranch>) -> Option<String> {
    p.map(|p| p.name)
}

/// One scenario on two copies: real `git` moves around on both; then Git's `checkout -` on one
/// and RepoTailor's back on the other must end on the same `HEAD`.
fn same_as_git(steps: &[&[&str]]) {
    let (_t1, g) = repo();
    let (_t2, t) = repo();
    for s in steps {
        git(&g, s);
        git(&t, s);
    }
    let git_prev = git(&g, &["rev-parse", "--symbolic-full-name", "@{-1}"])
        .trim()
        .to_owned();
    let prev = back::previous(&t).unwrap().expect("a previous branch");
    assert_eq!(format!("refs/heads/{}", prev.name), git_prev, "{steps:?}");
    git(&g, &["checkout", "-q", "-"]);
    let _ = log();
    back::switch_back(&writer(), &t).unwrap();
    assert_eq!(head(&t), head(&g), "{steps:?}");
}

#[test]
fn b1_the_previous_branch_is_what_git_checkout_dash_goes_to() {
    same_as_git(&[&["checkout", "-q", "a"]]);
    same_as_git(&[&["checkout", "-q", "a"], &["checkout", "-q", "b"]]);
    same_as_git(&[
        &["checkout", "-q", "a"],
        &["checkout", "-q", "b"],
        &["checkout", "-q", "-"],
    ]);
    same_as_git(&[
        &["switch", "-q", "a"],
        &["switch", "-q", "main"],
        &["switch", "-q", "a"],
    ]);
    same_as_git(&[
        &["checkout", "-q", "-b", "c"],
        &["checkout", "-q", "a"],
        &["checkout", "-q", "main"],
        &["checkout", "-q", "-"],
        &["checkout", "-q", "b"],
    ]);
}

#[test]
fn b1_switching_back_twice_returns_to_where_it_started() {
    let (_t, dir) = repo();
    let _ = log();
    let w = writer();
    git(&dir, &["checkout", "-q", "a"]);
    back::switch_back(&w, &dir).unwrap();
    assert_eq!(head(&dir), "main");
    back::switch_back(&w, &dir).unwrap();
    assert_eq!(head(&dir), "a");
}

#[test]
fn b1_entries_written_by_the_app_count() {
    let (_t, dir) = repo();
    let _ = log();
    let w = writer();
    w.checkout(&dir, "a").unwrap();
    w.checkout(&dir, "b").unwrap();
    let p = back::previous(&dir).unwrap().unwrap();
    assert_eq!(p.name, "a");
    assert_eq!(
        format!("refs/heads/{}", p.name),
        git(&dir, &["rev-parse", "--symbolic-full-name", "@{-1}"]).trim()
    );
    back::switch_back(&w, &dir).unwrap();
    assert_eq!(head(&dir), "a");
    back::switch_back(&w, &dir).unwrap();
    assert_eq!(head(&dir), "b");
    // The repository tells the same story to Git: its `checkout -` follows the app's moves.
    git(&dir, &["checkout", "-q", "-"]);
    assert_eq!(head(&dir), "a");
}

#[test]
fn b2_detached_states_are_followed_as_git_does() {
    let (_t1, g) = repo();
    let (_t2, t) = repo();
    let _ = log();
    for d in [&g, &t] {
        git(d, &["checkout", "-q", "a"]);
        git(d, &["checkout", "-q", "--detach", "main"]);
    }
    // Detached on `main`'s commit: back goes to `a`.
    let p = back::previous(&t).unwrap().unwrap();
    assert_eq!((p.name.as_str(), p.detached), ("a", false));
    git(&g, &["checkout", "-q", "-"]);
    back::switch_back(&writer(), &t).unwrap();
    assert_eq!(head(&t), head(&g));
    assert_eq!(head(&t), "a");
    // And back again lands detached on that commit, like `git checkout -`.
    let p = back::previous(&t).unwrap().unwrap();
    assert!(p.detached, "{p:?}");
    assert_eq!(p.target, git(&t, &["rev-parse", "main"]).trim());
    git(&g, &["checkout", "-q", "-"]);
    back::switch_back(&writer(), &t).unwrap();
    assert_eq!(head(&t), head(&g));
    assert_eq!(head(&t), git(&t, &["rev-parse", "main"]));
}

#[test]
fn b3_a_deleted_previous_branch_and_a_fresh_repository_are_refused_clearly() {
    let (_t, dir) = repo();
    let _ = log();
    assert_eq!(names(back::previous(&dir).unwrap()), None);
    let err = back::switch_back(&writer(), &dir).unwrap_err().to_string();
    assert!(err.contains("no previous"), "{err}");

    git(&dir, &["checkout", "-q", "a"]);
    git(&dir, &["branch", "-q", "-D", "main"]);
    let p = back::previous(&dir).unwrap().unwrap();
    assert_eq!(p.name, "main");
    assert!(!p.exists);
    let before = witness(&dir);
    let err = back::switch_back(&writer(), &dir).unwrap_err().to_string();
    assert!(
        err.contains("main") && err.contains("no longer exists"),
        "{err}"
    );
    assert_eq!(witness(&dir), before, "a refusal changes nothing");
}

#[test]
fn b4_going_back_is_an_operation_with_undo_and_carries_changes_like_a_switch() {
    let (_t, dir) = repo();
    let log = log();
    let w = writer();
    w.checkout(&dir, "a").unwrap();
    let before = witness(&dir);
    let n = log.count(&dir);
    let result = back::switch_back(&w, &dir).unwrap();
    assert_eq!(head(&dir), "main");
    assert_eq!(log.count(&dir), n + 1, "one operation");
    assert!(result.reload);
    // Undo takes it back.
    let op = rpt_app::undo::state(&dir)
        .unwrap()
        .undo
        .expect("an undo is offered");
    assert!(op.stale.is_none(), "{op:?}");
    w.undo_operation(&dir, &op.id).unwrap();
    assert_eq!(witness(&dir), before);
    assert_eq!(head(&dir), "a");

    // Uncommitted changes: the switch parks them like any other (wave 2, strand E).
    write(&dir, "a.txt", "dirty\n");
    back::switch_back(&w, &dir).unwrap();
    assert_eq!(head(&dir), "main");
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt")).unwrap(),
        "one\ntwo\n"
    );
    w.checkout(&dir, "a").unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt")).unwrap(),
        "dirty\n"
    );
}

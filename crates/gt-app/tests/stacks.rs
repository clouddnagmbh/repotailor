// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 3, strand C, gate points C-1 to C-4 (docs/wellen/welle-3.md): stacked branches.
//! The metadata is `stack.<branch>.parent/base` in `.git/gittailor/config`; restacking is
//! `git rebase --onto <parent> <base> <branch>` for every branch above, one operation with one
//! undo; the stack push sends bottom up and stops at the first refusal; the PR chain opens the
//! missing pull requests with the parent as target. Real `git` builds the fixtures and is the
//! witness; the code under test never runs it.

mod undo_support;

use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use gt_app::AppError;
use gt_app::stacks::{GitStacks, StackPusher, StackService};
use gt_app::sync::Writer;
use tk_git::NoCredentials;
use tk_git_types::GitPullResult;
use tk_git_types::actions::{GitAction, GitUndoEntry};
use tk_secrets::{SecretError, SecretSlot, SecretStore};
use undo_support::*;

fn writer() -> Writer<'static> {
    log();
    Writer {
        profiles: None,
        committed: None,
        signer: None,
        credentials: &NoCredentials,
        identity: None,
        unsaved: false,
    }
}

#[derive(Default)]
struct Store(std::sync::Mutex<std::collections::HashMap<SecretSlot, String>>);

impl SecretStore for Store {
    fn get(&self, slot: &SecretSlot) -> Result<Option<String>, SecretError> {
        Ok(self.0.lock().unwrap().get(slot).cloned())
    }
    fn set(&self, slot: &SecretSlot, value: &str) -> Result<(), SecretError> {
        self.0
            .lock()
            .unwrap()
            .insert(slot.clone(), value.to_owned());
        Ok(())
    }
    fn delete(&self, slot: &SecretSlot) -> Result<(), SecretError> {
        self.0.lock().unwrap().remove(slot);
        Ok(())
    }
}

/// `main` with `shared.txt`, then `feature/a` (two commits), `feature/b` on it (two) and
/// `feature/c` on that (one); the checkout ends on `main`.
struct Stack {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
}

fn repo_with_stack() -> Stack {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tk_git::canonical(tmp.path()).unwrap().join("work");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "Ada"]);
    git(&dir, &["config", "user.email", "ada@example.org"]);
    write(&dir, "shared.txt", "base\n");
    commit(&dir, "init");
    for (branch, parent, files) in [
        ("feature/a", "main", &["a1", "a2"][..]),
        ("feature/b", "feature/a", &["b1", "b2"][..]),
        ("feature/c", "feature/b", &["c1"][..]),
    ] {
        git(&dir, &["checkout", "-q", "-b", branch, parent]);
        for f in files {
            write(&dir, &format!("{f}.txt"), format!("{f}\n"));
            commit(&dir, f);
        }
    }
    git(&dir, &["checkout", "-q", "main"]);
    Stack { _tmp: tmp, dir }
}

fn commit(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
}

fn rev(dir: &Path, name: &str) -> String {
    git(dir, &["rev-parse", name]).trim().to_owned()
}

fn service<'a>(w: &'a Writer<'a>, store: &'a Store) -> GitStacks<'a, 'a> {
    GitStacks {
        writer: w,
        store,
        pusher: None,
    }
}

fn track_all(s: &impl StackService, dir: &Path) {
    s.track(dir, "feature/a", "main").unwrap();
    s.track(dir, "feature/b", "feature/a").unwrap();
    s.track(dir, "feature/c", "feature/b").unwrap();
}

/// Amends the last commit of `feature/a` with other content (a change below the stack).
fn amend_a(dir: &Path, file: &str, text: &str) {
    git(dir, &["checkout", "-q", "feature/a"]);
    write(dir, file, text);
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "--amend", "-m", "a2, amended"]);
    git(dir, &["checkout", "-q", "main"]);
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if e.file_type().unwrap().is_dir() {
            copy_dir(&src, &dst);
        } else {
            std::fs::copy(&src, &dst).unwrap();
        }
    }
}

/// Every commit of `branch` above `main` as author, subject and tree.
fn commits(dir: &Path, branch: &str) -> String {
    git(
        dir,
        &[
            "log",
            "--reverse",
            "--format=%an|%ae|%s|%T",
            &format!("main..{branch}"),
        ],
    )
}

/// Every file under `.git` (path and bytes): a dry run must leave all of it alone.
fn dot_git(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.join(".git")];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            if e.file_type().unwrap().is_dir() {
                stack.push(e.path());
            } else {
                out.insert(
                    e.path()
                        .strip_prefix(dir)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                    std::fs::read(e.path()).unwrap(),
                );
            }
        }
    }
    out
}

// ---- C-1: the metadata ------------------------------------------------------------------------

#[test]
fn c1_stack_metadata_lives_in_git_gittailor_config() {
    let f = repo_with_stack();
    let (w, store) = (writer(), Store::default());
    let s = service(&w, &store);
    let before = std::fs::read(f.dir.join(".git/config")).unwrap();
    track_all(&s, &f.dir);
    // Readable with plain git, nothing in `.git/config`.
    let own = git(
        &f.dir,
        &[
            "config",
            "-f",
            ".git/gittailor/config",
            "--get-regexp",
            r"^stack\.",
        ],
    );
    let a = rev(&f.dir, "main");
    assert!(own.contains("stack.feature/a.parent main"), "{own}");
    assert!(own.contains(&format!("stack.feature/a.base {a}")), "{own}");
    assert!(own.contains("stack.feature/b.parent feature/a"), "{own}");
    assert!(
        own.contains(&format!(
            "stack.feature/b.base {}",
            rev(&f.dir, "feature/a")
        )),
        "{own}"
    );
    assert_eq!(std::fs::read(f.dir.join(".git/config")).unwrap(), before);

    let list = s.list(&f.dir).unwrap();
    assert_eq!(list.stacks.len(), 1);
    let st = &list.stacks[0];
    assert_eq!(st.trunk, "main");
    let names: Vec<&str> = st.branches.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["feature/a", "feature/b", "feature/c"]);
    assert_eq!(st.branches[0].commits, 2);
    assert_eq!(st.branches[1].commits, 2);
    assert_eq!(st.branches[2].commits, 1);
    assert!(st.branches.iter().all(|b| !b.needs_restack && !b.published));
    assert_eq!(st.branches[1].parent.as_deref(), Some("feature/a"));

    // Renaming keeps the place of the branch, deleting hangs its children on its parent.
    w.apply(
        &f.dir,
        &GitAction::RenameBranch {
            from: "feature/b".into(),
            to: "feature/beta".into(),
        },
    )
    .unwrap();
    let own = git(
        &f.dir,
        &[
            "config",
            "-f",
            ".git/gittailor/config",
            "--get-regexp",
            r"^stack\.",
        ],
    );
    assert!(own.contains("stack.feature/beta.parent feature/a"), "{own}");
    assert!(own.contains("stack.feature/c.parent feature/beta"), "{own}");
    assert!(!own.contains("stack.feature/b."), "{own}");
    w.apply(
        &f.dir,
        &GitAction::DeleteBranch {
            name: "feature/beta".into(),
            force: true,
        },
    )
    .unwrap();
    let own = git(
        &f.dir,
        &[
            "config",
            "-f",
            ".git/gittailor/config",
            "--get-regexp",
            r"^stack\.",
        ],
    );
    assert!(own.contains("stack.feature/c.parent feature/a"), "{own}");
    assert!(!own.contains("feature/beta"), "{own}");
    let list = s.list(&f.dir).unwrap();
    let names: Vec<&str> = list.stacks[0]
        .branches
        .iter()
        .map(|b| b.name.as_str())
        .collect();
    assert_eq!(names, ["feature/a", "feature/c"]);
    // A loop and a missing branch are refused.
    assert!(s.track(&f.dir, "feature/a", "feature/c").is_err());
    assert!(s.track(&f.dir, "feature/a", "nope").is_err());
    // Untracking hangs the children on the parent as well.
    s.untrack(&f.dir, "feature/a").unwrap();
    let own = git(
        &f.dir,
        &[
            "config",
            "-f",
            ".git/gittailor/config",
            "--get-regexp",
            r"^stack\.",
        ],
    );
    assert!(own.contains("stack.feature/c.parent main"), "{own}");
    assert!(!own.contains("stack.feature/a."), "{own}");
}

// ---- C-2: restack -----------------------------------------------------------------------------

/// The branches above `feature/a` after real `git rebase --onto`, in a copy of `f`.
fn real_restack(f: &Stack, old_a: &str, old_b: &str) -> Stack {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tk_git::canonical(tmp.path()).unwrap().join("work");
    copy_dir(&f.dir, &dir);
    git(
        &dir,
        &["rebase", "-q", "--onto", "feature/a", old_a, "feature/b"],
    );
    git(
        &dir,
        &["rebase", "-q", "--onto", "feature/b", old_b, "feature/c"],
    );
    git(&dir, &["checkout", "-q", "main"]);
    Stack { _tmp: tmp, dir }
}

#[test]
fn c2_restack_equals_git_rebase_onto_and_is_one_operation() {
    let f = repo_with_stack();
    let (w, store) = (writer(), Store::default());
    let s = service(&w, &store);
    track_all(&s, &f.dir);
    let (old_a, old_b) = (rev(&f.dir, "feature/a"), rev(&f.dir, "feature/b"));
    amend_a(&f.dir, "a2.txt", "a2 amended\n");
    let witness_before = witness(&f.dir);
    let git_dir_before = dot_git(&f.dir);

    let list = s.list(&f.dir).unwrap();
    let flags: Vec<bool> = list.stacks[0]
        .branches
        .iter()
        .map(|b| b.needs_restack)
        .collect();
    assert_eq!(flags, [false, true, true], "{list:?}");

    // The dry run shows every branch that moves, and changes nothing, not even a loose object.
    let dry = s.restack_plan(&f.dir, "feature/a").unwrap();
    assert_eq!(dot_git(&f.dir), git_dir_before, ".git changed");
    assert_eq!(witness(&f.dir), witness_before);
    let moved: Vec<&str> = dry.refs.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(moved, ["refs/heads/feature/b", "refs/heads/feature/c"]);
    assert_eq!(dry.refs[0].before.as_deref(), Some(old_b.as_str()));
    assert_ne!(dry.refs[0].after, dry.refs[0].before);
    assert!(dry.blocked.is_none() && dry.conflicts.is_empty());
    assert!(!dry.left_behind.is_empty(), "{dry:?}");
    assert!(!dry.files.is_empty(), "{dry:?}");
    assert!(!dry.graph.commits.is_empty());

    let ops_before = log().count(&f.dir);
    let done = s.restack(&f.dir, "feature/a").unwrap();
    assert_eq!(log().count(&f.dir), ops_before + 1, "one operation");
    assert!(done.outcome.is_none());
    assert_eq!(done.operation.action, "stack-restack");
    let after = witness(&f.dir);

    // Trees, messages and authors of every commit equal real `git rebase --onto`.
    let real = real_restack(&f, &old_a, &old_b);
    for b in ["feature/a", "feature/b", "feature/c"] {
        assert_eq!(commits(&f.dir, b), commits(&real.dir, b), "{b}");
    }
    let list = s.list(&f.dir).unwrap();
    assert!(
        list.stacks[0].branches.iter().all(|b| !b.needs_restack),
        "{list:?}"
    );
    assert_eq!(list.stacks[0].branches[1].base, rev(&f.dir, "feature/a"));
    // Restacking again is refused: nothing to do.
    assert!(s.restack(&f.dir, "feature/a").is_err());

    // One undo puts every branch back, byte for byte (invariant 2).
    w.undo_operation(&f.dir, &done.operation.id).unwrap();
    let back = witness(&f.dir);
    assert_eq!(back, witness_before, "{}", diff(&witness_before, &back));
    // The metadata is not part of the undo, and heals itself: the branches need a restack
    // again, and doing it again gives the same result.
    let list = s.list(&f.dir).unwrap();
    let flags: Vec<bool> = list.stacks[0]
        .branches
        .iter()
        .map(|b| b.needs_restack)
        .collect();
    assert_eq!(flags, [false, true, true]);
    s.restack(&f.dir, "feature/a").unwrap();
    for b in ["feature/b", "feature/c"] {
        assert_eq!(
            commits(&f.dir, b),
            commits(&real.dir, b),
            "{b} after undo and again"
        );
    }
    assert_eq!(
        git(&f.dir, &["ls-tree", "-r", "feature/c"]),
        git(&real.dir, &["ls-tree", "-r", "feature/c"])
    );
    let _ = after;
}

#[test]
fn restacking_with_a_branch_of_the_stack_checked_out_updates_its_files() {
    let f = repo_with_stack();
    let (w, store) = (writer(), Store::default());
    let s = service(&w, &store);
    track_all(&s, &f.dir);
    let (old_a, old_b) = (rev(&f.dir, "feature/a"), rev(&f.dir, "feature/b"));
    amend_a(&f.dir, "a2.txt", "a2 amended\n");
    git(&f.dir, &["checkout", "-q", "feature/c"]);
    // Changes in the way: refused as a whole, nothing moves.
    write(&f.dir, "c1.txt", "edited\n");
    let dirty = witness(&f.dir);
    let e = s.restack(&f.dir, "feature/a").unwrap_err();
    assert!(matches!(e, AppError::Git { .. }), "{e:?}");
    assert_eq!(witness(&f.dir), dirty);
    git(&f.dir, &["checkout", "-q", "--", "c1.txt"]);
    let clean = witness(&f.dir);
    let done = s.restack(&f.dir, "feature/a").unwrap();
    assert!(done.reload);
    assert_eq!(
        git(&f.dir, &["rev-parse", "--abbrev-ref", "HEAD"]).trim(),
        "feature/c"
    );
    assert_eq!(read_file(&f.dir, "a2.txt"), "a2 amended\n");
    assert_eq!(git(&f.dir, &["status", "--porcelain"]).trim(), "");
    let real = real_restack(&f, &old_a, &old_b);
    for b in ["feature/b", "feature/c"] {
        assert_eq!(commits(&f.dir, b), commits(&real.dir, b));
    }
    w.undo_operation(&f.dir, &done.operation.id).unwrap();
    assert_eq!(witness(&f.dir), clean);
}

fn read_file(dir: &Path, rel: &str) -> String {
    std::fs::read_to_string(dir.join(rel)).unwrap()
}

#[test]
fn a_conflict_stops_the_restack_in_git_s_own_format() {
    let f = repo_with_stack();
    let (w, store) = (writer(), Store::default());
    let s = service(&w, &store);
    // `feature/b` edits the line `feature/a` is amended to change.
    git(&f.dir, &["checkout", "-q", "feature/a"]);
    write(&f.dir, "shared.txt", "from a\n");
    commit(&f.dir, "a edits shared");
    git(&f.dir, &["checkout", "-q", "-b", "feature/x", "feature/a"]);
    write(&f.dir, "shared.txt", "from x\n");
    commit(&f.dir, "x edits shared");
    git(&f.dir, &["checkout", "-q", "main"]);
    s.track(&f.dir, "feature/a", "main").unwrap();
    s.track(&f.dir, "feature/x", "feature/a").unwrap();
    let (old_x, base_x) = (rev(&f.dir, "feature/x"), rev(&f.dir, "feature/a"));
    git(&f.dir, &["checkout", "-q", "feature/a"]);
    write(&f.dir, "shared.txt", "from a, amended\n");
    git(&f.dir, &["add", "-A"]);
    git(
        &f.dir,
        &["commit", "-q", "--amend", "-m", "a edits shared again"],
    );
    git(&f.dir, &["checkout", "-q", "main"]);

    let dry = s.restack_plan(&f.dir, "feature/a").unwrap();
    assert_eq!(
        dry.conflicts,
        ["shared.txt".to_owned()]
            .map(|p| if p.starts_with('/') {
                p
            } else {
                format!("/{p}")
            })
            .to_vec()
    );
    let done = s.restack(&f.dir, "feature/a").unwrap();
    assert!(
        matches!(done.outcome, Some(GitPullResult::Conflicts { .. })),
        "{done:?}"
    );
    assert!(f.dir.join(".git/rebase-merge").is_dir());
    assert!(git(&f.dir, &["status"]).contains("rebase in progress"));
    // Not restacked yet: the metadata still names the base it had.
    let own = git(
        &f.dir,
        &[
            "config",
            "-f",
            ".git/gittailor/config",
            "stack.feature/x.base",
        ],
    );
    assert_eq!(own.trim(), base_x);
    assert_eq!(rev(&f.dir, "feature/x"), old_x);
    // git itself ends it.
    git(&f.dir, &["rebase", "--abort"]);
}

// ---- C-3: pushing -----------------------------------------------------------------------------

/// A pusher that runs real `git push --force-with-lease` against the local remote and records
/// what it was asked to send; the real one needs the kit's `ForcePush` (wave 3, strand B).
struct GitPusher {
    calls: std::cell::RefCell<Vec<String>>,
}

impl GitPusher {
    fn push(
        &self,
        dir: &Path,
        branch: &str,
        lease: Option<&str>,
    ) -> Result<Option<GitUndoEntry>, AppError> {
        self.calls.borrow_mut().push(branch.to_owned());
        let mut cmd = std::process::Command::new("git");
        cmd.args(["push", "-q"]);
        match lease {
            Some(expect) => cmd.arg(format!("--force-with-lease=refs/heads/{branch}:{expect}")),
            None => cmd.arg("-u"),
        };
        let out = cmd
            .args(["origin", &format!("{branch}:{branch}")])
            .current_dir(dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .output()
            .unwrap();
        if out.status.success() {
            Ok(None)
        } else {
            Err(AppError::Git {
                message: format!(
                    "the server refused: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ),
            })
        }
    }
}

impl StackPusher for GitPusher {
    fn publish(
        &self,
        dir: &Path,
        branch: &str,
        _remote: &str,
    ) -> Result<Option<GitUndoEntry>, AppError> {
        self.push(dir, branch, None)
    }
    fn force_push(
        &self,
        dir: &Path,
        branch: &str,
        expect: &str,
    ) -> Result<Option<GitUndoEntry>, AppError> {
        self.push(dir, branch, Some(expect))
    }
}

/// The stack, pushed to a bare local remote, then `feature/a` amended and the stack restacked.
fn published_and_restacked() -> (Stack, PathBuf) {
    let f = repo_with_stack();
    let remote = f.dir.parent().unwrap().join("remote.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare", "-b", "main"]);
    git(
        &f.dir,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(
        &f.dir,
        &[
            "push",
            "-q",
            "-u",
            "origin",
            "main",
            "feature/a",
            "feature/b",
            "feature/c",
        ],
    );
    let (w, store) = (writer(), Store::default());
    let s = service(&w, &store);
    track_all(&s, &f.dir);
    amend_a(&f.dir, "a2.txt", "a2 amended\n");
    s.restack(&f.dir, "feature/a").unwrap();
    (f, remote)
}

#[test]
fn c3_stack_push_sends_bottom_up_with_a_lease() {
    let (f, remote) = published_and_restacked();
    let (w, store) = (writer(), Store::default());
    let pusher = GitPusher {
        calls: Default::default(),
    };
    let s = GitStacks {
        writer: &w,
        store: &store,
        pusher: Some(&pusher),
    };
    let list = s.list(&f.dir).unwrap();
    assert!(
        list.stacks[0].branches.iter().all(|b| b.published),
        "{list:?}"
    );
    // Local differs from the remote now: the branches are ahead and behind.
    let ops = log().count(&f.dir);
    let done = s.push(&f.dir, "feature/b").unwrap();
    assert_eq!(
        *pusher.calls.borrow(),
        ["feature/a", "feature/b", "feature/c"]
    );
    assert_eq!(log().count(&f.dir), ops + 1, "one operation");
    for b in ["feature/a", "feature/b", "feature/c"] {
        assert_eq!(rev(&remote, b), rev(&f.dir, b), "{b}");
    }
    assert_eq!(done.operation.action, "stack-push");
    // Everything is sent: nothing left to do.
    assert!(s.push(&f.dir, "feature/a").is_err());
}

#[test]
fn c3_the_first_refusal_stops_and_nothing_after_it_is_sent() {
    let (f, remote) = published_and_restacked();
    // Someone pushes onto `feature/b` after our last fetch: the lease on it fails.
    let other = f.dir.parent().unwrap().join("other");
    git(
        f.dir.parent().unwrap(),
        &["clone", "-q", remote.to_str().unwrap(), "other"],
    );
    git(&other, &["config", "user.name", "Bob"]);
    git(&other, &["config", "user.email", "bob@example.org"]);
    git(&other, &["checkout", "-q", "feature/b"]);
    write(&other, "bob.txt", "bob\n");
    commit(&other, "bob was here");
    git(&other, &["push", "-q", "origin", "feature/b"]);
    let (old_b_remote, old_c_remote) = (rev(&remote, "feature/b"), rev(&remote, "feature/c"));

    let (w, store) = (writer(), Store::default());
    let pusher = GitPusher {
        calls: Default::default(),
    };
    let s = GitStacks {
        writer: &w,
        store: &store,
        pusher: Some(&pusher),
    };
    let e = s.push(&f.dir, "feature/a").unwrap_err();
    let AppError::Git { message } = e else {
        panic!("{e:?}")
    };
    assert!(message.contains("feature/b was not sent"), "{message}");
    assert!(message.contains("Sent: feature/a"), "{message}");
    assert_eq!(
        *pusher.calls.borrow(),
        ["feature/a", "feature/b"],
        "feature/c was asked for"
    );
    assert_eq!(rev(&remote, "feature/a"), rev(&f.dir, "feature/a"));
    assert_eq!(rev(&remote, "feature/b"), old_b_remote);
    assert_eq!(rev(&remote, "feature/c"), old_c_remote);
}

#[test]
fn the_real_lease_path_runs_once_the_kit_has_force_push() {
    let (f, remote) = published_and_restacked();
    let (w, store) = (writer(), Store::default());
    let s = service(&w, &store);
    match s.push(&f.dir, "feature/a") {
        Ok(_) => {
            for b in ["feature/a", "feature/b", "feature/c"] {
                assert_eq!(rev(&remote, b), rev(&f.dir, b), "{b}");
            }
        }
        Err(e) => panic!("{e}"),
    }
}

/// The stack push runs the seams before every push (`pre-push`, the secret scan, the LFS
/// upload) for each force push, like a single force push does: a refusing `pre-push` hook
/// stops it before anything is sent.
#[cfg(unix)]
#[test]
fn the_stack_force_push_runs_the_pre_push_hook() {
    use std::os::unix::fs::PermissionsExt;
    let (f, remote) = published_and_restacked();
    let hook = f.dir.join(".git/hooks/pre-push");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, "#!/bin/sh\necho refused by pre-push >&2\nexit 1\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let before: Vec<String> = ["feature/a", "feature/b", "feature/c"]
        .iter()
        .map(|b| rev(&remote, b))
        .collect();
    let (w, store) = (writer(), Store::default());
    let err = service(&w, &store).push(&f.dir, "feature/a").unwrap_err();
    assert!(err.to_string().contains("pre-push"), "{err}");
    let after: Vec<String> = ["feature/a", "feature/b", "feature/c"]
        .iter()
        .map(|b| rev(&remote, b))
        .collect();
    assert_eq!(after, before, "nothing was sent");
}

// ---- C-4: the PR chain ------------------------------------------------------------------------

struct Seen {
    line: String,
    body: serde_json::Value,
}

/// A GitHub API stub: answers `n` requests; the list holds the PRs in `existing`, creating one
/// answers with the next number and echoes head and base.
fn stub(n: usize, existing: serde_json::Value) -> (String, mpsc::Receiver<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut next = 6;
        for _ in 0..n {
            let (conn, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(conn.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut len = 0usize;
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                let h = h.trim_end().to_ascii_lowercase();
                if h.is_empty() {
                    break;
                }
                if let Some(v) = h.strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; len];
            reader.read_exact(&mut body).unwrap();
            let body: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
            let reply = if line.starts_with("GET") {
                existing.clone()
            } else {
                let number = next;
                next += 1;
                serde_json::json!({
                    "number": number, "title": body["title"], "state": "open", "draft": false,
                    "user": {"login": "ada"},
                    "head": {"ref": body["head"], "sha": "1111111111111111111111111111111111111111"},
                    "base": {"ref": body["base"], "sha": "2222222222222222222222222222222222222222"},
                    "html_url": format!("https://github.com/acme/app/pull/{number}"),
                    "updated_at": "2026-11-27T10:00:00Z"
                })
            };
            let text = reply.to_string();
            let mut out = conn;
            write!(
                out,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            )
            .unwrap();
            tx.send(Seen {
                line: line.trim().to_owned(),
                body,
            })
            .unwrap();
        }
    });
    (format!("http://127.0.0.1:{port}"), rx)
}

fn review_repo(api: &str) -> tk_review::ReviewRepo {
    tk_review::ReviewRepo {
        kind: tk_review::ReviewKind::Github,
        host: "github.com".into(),
        api: api.into(),
        project: "acme/app".into(),
    }
}

#[test]
fn c4_pr_chain_opens_the_missing_pull_requests_against_the_parent() {
    let (f, _remote) = published_and_restacked();
    let (w, store) = (writer(), Store::default());
    store
        .set(
            &tk_review::token_slot("github.com"),
            &["test", "token"].join("-"),
        )
        .unwrap();
    let s = service(&w, &store);
    // `feature/a` has its PR already (to main); `feature/b` and `feature/c` have none.
    let existing = serde_json::json!([{
        "number": 5, "title": "a", "state": "open", "draft": false, "user": {"login": "ada"},
        "head": {"ref": "feature/a", "sha": "1111111111111111111111111111111111111111"},
        "base": {"ref": "main", "sha": "2222222222222222222222222222222222222222"},
        "html_url": "https://github.com/acme/app/pull/5", "updated_at": "2026-11-27T10:00:00Z"
    }]);
    let (api, seen) = stub(3, existing);
    let prs = s
        .pull_requests_on(&f.dir, &review_repo(&api), "feature/c")
        .unwrap();
    let numbers: Vec<u64> = prs.iter().map(|p| p.number).collect();
    assert_eq!(numbers, [5, 6, 7]);
    let bases: Vec<&str> = prs.iter().map(|p| p.base.as_str()).collect();
    assert_eq!(bases, ["main", "feature/a", "feature/b"]);
    assert!(prs.iter().all(|p| p.state == "open"));

    let list = seen.recv().unwrap();
    assert!(
        list.line.starts_with("GET /repos/acme/app/pulls"),
        "{}",
        list.line
    );
    let b = seen.recv().unwrap();
    assert!(
        b.line.starts_with("POST /repos/acme/app/pulls"),
        "{}",
        b.line
    );
    assert_eq!(b.body["head"], "feature/b");
    assert_eq!(b.body["base"], "feature/a");
    assert_eq!(b.body["title"], "b1");
    let text = b.body["body"].as_str().unwrap();
    assert!(text.contains("#5 `feature/a`"), "{text}");
    assert!(text.contains("2. `feature/b` (this one)"), "{text}");
    assert!(text.contains("3. `feature/c`"), "{text}");
    let c = seen.recv().unwrap();
    assert_eq!(c.body["head"], "feature/c");
    assert_eq!(c.body["base"], "feature/b");
    assert!(c.body["body"].as_str().unwrap().contains("#6 `feature/b`"));
}

#[test]
fn c4_an_unpublished_branch_stops_the_chain_before_anything_is_opened() {
    let f = repo_with_stack();
    let (w, store) = (writer(), Store::default());
    store
        .set(
            &tk_review::token_slot("github.com"),
            &["test", "token"].join("-"),
        )
        .unwrap();
    let s = service(&w, &store);
    track_all(&s, &f.dir);
    // The stub answers only the list: a create would hang the test on the missing connection.
    let (api, seen) = stub(1, serde_json::json!([]));
    let e = s
        .pull_requests_on(&f.dir, &review_repo(&api), "feature/a")
        .unwrap_err();
    assert!(e.to_string().contains("not on the server yet"), "{e}");
    assert!(seen.recv().unwrap().line.starts_with("GET"));
    // A missing token asks for one.
    let none = Store::default();
    let s = service(&w, &none);
    let e = s
        .pull_requests_on(&f.dir, &review_repo("http://127.0.0.1:9"), "feature/a")
        .unwrap_err();
    assert_eq!(
        e,
        AppError::GitAuth {
            message: "github.com".into()
        }
    );
}

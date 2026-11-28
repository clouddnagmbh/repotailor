// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, strand D, gate point D-5 (docs/wellen/welle-3.md): a sparse checkout in cone mode
//! leaves `.git/info/sparse-checkout`, `core.sparseCheckout`, `core.sparseCheckoutCone`, the
//! index flags and the working tree as `git sparse-checkout set --cone` does, and `git status`
//! the same; local changes in folders that would go block with nothing changed; undo brings the
//! files and the configuration back byte for byte. Real `git` is the twin and the witness.

mod tm_support;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rpt_app::submodules::{self, GitSubmodules, SparseCheckout, SubmoduleService};
use rpt_app::sync::Writer;
use rpt_app::{oplog::OperationLog, timemachine, undo};
use tk_git::NoCredentials;
use tm_support::{disk, git, seen, write};

fn writer() -> Writer<'static> {
    let log: Arc<dyn OperationLog> = timemachine::operation_log();
    undo::install_operation_log(log);
    Writer {
        profiles: None,
        committed: None,
        signer: None,
        credentials: &NoCredentials,
        identity: None,
        unsaved: false,
    }
}

/// `top.txt`, `a/x`, `a/b/y`, `c/z`, `d/e/w`.
fn files_repo(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "core.autocrlf", "false"]);
    for (p, t) in [
        ("top.txt", "1\n"),
        ("a/x", "2\n"),
        ("a/b/y", "3\n"),
        ("c/z", "4\n"),
        ("d/e/w", "5\n"),
    ] {
        write(dir, p, t);
    }
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", "init"]);
}

struct Twins {
    _tmp: tempfile::TempDir,
    ours: PathBuf,
    theirs: PathBuf,
}

fn twins() -> Twins {
    let tmp = tempfile::tempdir().unwrap();
    let root = tk_git::canonical(tmp.path()).unwrap();
    let (ours, theirs) = (root.join("ours"), root.join("theirs"));
    files_repo(&ours);
    files_repo(&theirs);
    Twins {
        _tmp: tmp,
        ours,
        theirs,
    }
}

fn file(dir: &Path, rel: &str) -> Option<String> {
    std::fs::read_to_string(dir.join(".git").join(rel)).ok()
}

/// What `git` keeps of a sparse checkout, and what it shows of the working tree.
fn sparse_seen(dir: &Path) -> String {
    format!(
        "config:\n{:?}\nconfig.worktree:\n{:?}\npatterns:\n{:?}\nlist:\n{}flags:\n{}status:\n{}files:\n{}",
        file(dir, "config"),
        file(dir, "config.worktree"),
        file(dir, "info/sparse-checkout"),
        String::from_utf8_lossy(&tm_support::run(dir, &["sparse-checkout", "list"]).stdout),
        git(dir, &["ls-files", "-t"]),
        git(dir, &["status", "--porcelain=v2", "--untracked-files=all"]),
        disk(dir),
    )
}

fn cone(dirs: &[&str]) -> SparseCheckout {
    SparseCheckout {
        enabled: true,
        cone: true,
        patterns: dirs.iter().map(|d| (*d).to_owned()).collect(),
    }
}

#[test]
fn d5_sparse_set_cone_equals_git_and_undo_restores_files_and_config() {
    let t = twins();
    let w = writer();
    let s = GitSubmodules::default();
    let before = sparse_seen(&t.ours);
    let state_before = seen(&t.ours);
    assert!(!s.sparse(&t.ours).unwrap().enabled);

    git(&t.theirs, &["sparse-checkout", "set", "--cone", "a/b", "d"]);
    let done = s.set_sparse(&t.ours, &cone(&["/a/b/", "d"])).unwrap();
    assert_eq!(done.operation.action, submodules::ACTION_SPARSE);
    assert!(done.operation.snapshot.is_some());
    assert_eq!(sparse_seen(&t.ours), sparse_seen(&t.theirs));
    assert!(!t.ours.join("c/z").exists() && t.ours.join("a/x").exists());
    assert_eq!(s.sparse(&t.ours).unwrap(), cone(&["a/b", "d"]));
    // RepoTailor's own reads agree: nothing changed, nothing deleted.
    assert!(
        rpt_app::git::read::status(&t.ours)
            .unwrap()
            .files
            .is_empty()
    );

    // Another cone: folders come back and go.
    git(&t.theirs, &["sparse-checkout", "set", "--cone", "c"]);
    let second = s.set_sparse(&t.ours, &cone(&["c"])).unwrap();
    assert_eq!(sparse_seen(&t.ours), sparse_seen(&t.theirs));

    // Undo, twice: back to the first cone, then to no sparse checkout at all, byte for byte.
    let undone = w.undo_operation(&t.ours, &second.operation.id).unwrap();
    git(&t.theirs, &["sparse-checkout", "set", "--cone", "a/b", "d"]);
    assert_eq!(sparse_seen(&t.ours), sparse_seen(&t.theirs));
    w.undo_operation(&t.ours, &done.operation.id).unwrap();
    assert_eq!(sparse_seen(&t.ours), before);
    assert_eq!(seen(&t.ours), state_before);
    // Redo brings the first cone again.
    let _ = undone;
    let redo = undo::state(&t.ours).unwrap().redo.unwrap();
    w.redo_operation(&t.ours, &redo.id).unwrap();
    assert_eq!(s.sparse(&t.ours).unwrap(), cone(&["a/b", "d"]));
}

#[test]
fn d5_disable_equals_git_sparse_checkout_disable() {
    let t = twins();
    let _w = writer();
    let s = GitSubmodules::default();
    git(&t.theirs, &["sparse-checkout", "set", "--cone", "a"]);
    s.set_sparse(&t.ours, &cone(&["a"])).unwrap();
    assert_eq!(sparse_seen(&t.ours), sparse_seen(&t.theirs));
    git(&t.theirs, &["sparse-checkout", "disable"]);
    s.set_sparse(
        &t.ours,
        &SparseCheckout {
            enabled: false,
            cone: true,
            patterns: Vec::new(),
        },
    )
    .unwrap();
    assert_eq!(sparse_seen(&t.ours), sparse_seen(&t.theirs));
    assert!(t.ours.join("c/z").exists());
}

#[test]
fn d5_local_changes_in_a_folder_that_would_go_block() {
    let t = twins();
    let _w = writer();
    let s = GitSubmodules::default();
    write(&t.ours, "c/z", "mine\n");
    write(&t.ours, "c/new.txt", "untracked\n");
    let before = sparse_seen(&t.ours);
    let err = s.set_sparse(&t.ours, &cone(&["a"])).unwrap_err();
    assert!(err.to_string().contains("c/z"), "{err}");
    assert_eq!(sparse_seen(&t.ours), before);
    // Git leaves the changed file and the untracked one; RepoTailor refuses instead.
    assert!(rpt_app::undo::state(&t.ours).unwrap().undo.is_none());
    // Non-cone patterns are shown, not changed.
    let err = s
        .set_sparse(
            &t.ours,
            &SparseCheckout {
                enabled: true,
                cone: false,
                patterns: vec!["*.txt".into()],
            },
        )
        .unwrap_err();
    assert!(
        matches!(err, rpt_app::AppError::Unsupported { .. }),
        "{err}"
    );
    git(
        &t.theirs,
        &["sparse-checkout", "set", "--no-cone", "/*.txt"],
    );
    let shown = s.sparse(&t.theirs).unwrap();
    assert_eq!(
        (shown.enabled, shown.cone, shown.patterns),
        (true, false, vec!["/*.txt".to_owned()])
    );
}

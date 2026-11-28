// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, strand D, gate point D-6 (docs/wellen/welle-3.md): adding a worktree (new or existing
//! branch) leaves `.git/worktrees/<name>` and the folder as `git worktree add` does, and the new
//! one opens as a tab; removing one keeps its changes in a snapshot first, like
//! `git worktree remove --force` otherwise, and undo brings it back with them. Real `git` is the
//! twin and the witness. Not compared: the reflogs Git writes (`logs/HEAD`, `ORIG_HEAD`), which
//! RepoTailor's operations log replaces.

mod tm_support;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rpt_app::submodules::{self, GitSubmodules, SubmoduleService, WorktreeAdd};
use rpt_app::sync::Writer;
use rpt_app::{oplog::OperationLog, timemachine, undo};
use tk_git::NoCredentials;
use tm_support::{disk, fsck_clean, git, read, write};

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

fn files_repo(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "core.autocrlf", "false"]);
    write(dir, "a.txt", "a\n");
    write(dir, "dir/b.txt", "b\n");
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", "init"]);
    git(dir, &["branch", "topic"]);
    write(dir, "a.txt", "a2\n");
    git(dir, &["commit", "-qam", "second"]);
}

struct Twins {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl Twins {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tk_git::canonical(tmp.path()).unwrap();
        files_repo(&root.join("ours"));
        // A byte copy: the same commit ids.
        let out = std::process::Command::new("cp")
            .args(["-Rp", "ours", "theirs"])
            .current_dir(&root)
            .status()
            .unwrap();
        assert!(out.success());
        Self { _tmp: tmp, root }
    }
    fn ours(&self) -> PathBuf {
        self.root.join("ours")
    }
    fn theirs(&self) -> PathBuf {
        self.root.join("theirs")
    }
}

/// The admin folder, the `.git` file, index, status and files of the worktree at `wt`, with
/// the twin's root written as `<root>`.
fn worktree_seen(repo: &Path, name: &str, wt: &Path) -> String {
    let admin = repo.join(".git/worktrees").join(name);
    let rd = |p: &Path| std::fs::read_to_string(p).unwrap_or_else(|_| "<none>".into());
    let text = format!(
        "HEAD: {}commondir: {}gitdir: {}dot git: {}index:\n{}status:\n{}files:\n{}list:\n{}branches:\n{}",
        rd(&admin.join("HEAD")),
        rd(&admin.join("commondir")),
        rd(&admin.join("gitdir")),
        rd(&wt.join(".git")),
        git(wt, &["ls-files", "-s"]),
        git(wt, &["status", "--porcelain=v2", "--untracked-files=all"]),
        disk(wt),
        git(repo, &["worktree", "list", "--porcelain"]),
        git(
            repo,
            &[
                "for-each-ref",
                "--format=%(objectname) %(refname)",
                "refs/heads"
            ]
        ),
    );
    text.replace(
        &repo.parent().unwrap().to_string_lossy().into_owned(),
        "<root>",
    )
    .replace("/ours", "/<repo>")
    .replace("/theirs", "/<repo>")
}

#[test]
fn d6_worktree_add_equals_git_and_opens_as_a_tab() {
    let t = Twins::new();
    let _w = writer();
    let s = GitSubmodules::default();
    let (ours, theirs) = (t.ours(), t.theirs());
    // An existing branch.
    let (wo, wt) = (t.root.join("ours-topic"), t.root.join("theirs-topic"));
    git(
        &theirs,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "topic"],
    );
    let info = s
        .add_worktree(
            &ours,
            &WorktreeAdd {
                path: wo.to_string_lossy().into_owned(),
                branch: "topic".into(),
                new_branch: None,
            },
        )
        .unwrap();
    assert_eq!(PathBuf::from(&info.path), wo);
    assert_eq!(info.branch.as_deref(), Some("topic"));
    let mine = worktree_seen(&ours, "ours-topic", &wo).replace("ours-topic", "X");
    let theirs_seen = worktree_seen(&theirs, "theirs-topic", &wt).replace("theirs-topic", "X");
    assert_eq!(mine, theirs_seen);
    // As a tab of its own.
    let tab = rpt_app::find_worktree(&wo, None).unwrap();
    assert!(tab.linked);
    assert_eq!(PathBuf::from(&tab.id), wo);
    assert!(rpt_app::git::read::status(&wo).unwrap().files.is_empty());
    let summary = rpt_app::workspace::summary(&tab.id, &wo).unwrap();
    assert_eq!(summary.branch.as_deref(), Some("topic"));
    fsck_clean(&wo);

    // A new branch, started at `main`.
    let (wo, wt) = (t.root.join("ours-new"), t.root.join("theirs-new"));
    git(
        &theirs,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "feature",
            wt.to_str().unwrap(),
            "main",
        ],
    );
    let added = s
        .add_worktree(
            &ours,
            &WorktreeAdd {
                path: wo.to_string_lossy().into_owned(),
                branch: "main".into(),
                new_branch: Some("feature".into()),
            },
        )
        .unwrap();
    assert_eq!(added.branch.as_deref(), Some("feature"));
    let mine = worktree_seen(&ours, "ours-new", &wo)
        .replace("ours-new", "X")
        .replace("ours-topic", "Y");
    let other = worktree_seen(&theirs, "theirs-new", &wt)
        .replace("theirs-new", "X")
        .replace("theirs-topic", "Y");
    assert_eq!(mine, other);
    // A branch checked out elsewhere is refused; nothing changes.
    let err = s
        .add_worktree(
            &ours,
            &WorktreeAdd {
                path: t.root.join("again").to_string_lossy().into_owned(),
                branch: "feature".into(),
                new_branch: None,
            },
        )
        .unwrap_err();
    assert!(err.to_string().contains("checked out"), "{err}");
    assert!(!t.root.join("again").exists());

    // Undo of the add takes the folder, the admin folder and the new branch away.
    let op = undo::state(&ours).unwrap().undo.unwrap();
    assert_eq!(op.action, submodules::ACTION_WORKTREE_ADD);
    writer().undo_operation(&ours, &op.id).unwrap();
    assert!(!wo.exists());
    assert!(!ours.join(".git/worktrees/ours-new").exists());
    assert!(git(&ours, &["branch", "--list", "feature"]).is_empty());
    fsck_clean(&ours);
}

#[test]
fn d6_worktree_remove_keeps_its_changes_and_undo_brings_them_back() {
    let t = Twins::new();
    let w = writer();
    let s = GitSubmodules::default();
    let ours = t.ours();
    let wo = t.root.join("side");
    git(
        &ours,
        &["worktree", "add", "-q", wo.to_str().unwrap(), "topic"],
    );
    write(&wo, "a.txt", "changed\n");
    write(&wo, "new.txt", "untracked\n");
    git(&wo, &["add", "new.txt"]);
    write(&wo, "loose.txt", "loose\n");
    let before = worktree_seen(&ours, "side", &wo);

    // With changes only on request (`force`), and never the open one itself.
    let err = s.remove_worktree(&ours, "side", false).unwrap_err();
    assert!(err.to_string().contains("local changes"), "{err}");
    assert_eq!(worktree_seen(&ours, "side", &wo), before);
    let err = s.remove_worktree(&wo, "side", true).unwrap_err();
    assert!(err.to_string().contains("itself"), "{err}");

    let list = s.remove_worktree(&ours, "side", true).unwrap();
    assert_eq!(list.len(), 1);
    assert!(!wo.exists());
    assert!(!ours.join(".git/worktrees").exists());
    assert_eq!(
        git(&ours, &["worktree", "list", "--porcelain"])
            .lines()
            .count(),
        4
    );
    // The changes were kept in a snapshot first, and undo brings everything back.
    let op = undo::state(&ours).unwrap().undo.unwrap();
    assert_eq!(op.action, submodules::ACTION_WORKTREE_REMOVE);
    let snapshots = git(
        &ours,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/repotailor/snapshots/",
        ],
    );
    assert!(snapshots.contains("/wt-side/"), "{snapshots}");
    w.undo_operation(&ours, &op.id).unwrap();
    assert_eq!(worktree_seen(&ours, "side", &wo), before);
    assert_eq!(read(&wo, "loose.txt"), "loose\n");
    fsck_clean(&wo);
}

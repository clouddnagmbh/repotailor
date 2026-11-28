// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Gate points A-1, A-2, A-3, A-4, A-6, A-7 and A-9 of wave 2 (docs/wellen/welle-2.md): the
//! operation log, snapshots, restoring any point, retention, settings and linked working trees,
//! each checked against real `git`.

mod tm_support;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use rpt_app::oplog::{
    GitOperationLog, Operation, OperationLog, OperationSource, OperationStart, PendingOperation,
    RecoveryChoice, read_operation,
};
use rpt_app::timemachine::{
    GitTimeMachine, RestorePoint, SnapshotReason, TimeMachineService, TimeMachineSettings,
    TimelineEntry, TimelineQuery,
};
use tm_support::*;

static NOW: AtomicI64 = AtomicI64::new(1_800_000_000);

fn clock() -> i64 {
    NOW.load(Ordering::SeqCst)
}

/// A log and time machine on the test clock (one second later on every call of `tick`).
fn machine() -> (Arc<GitOperationLog>, GitTimeMachine) {
    let log = Arc::new(GitOperationLog::with_clock(clock));
    (log.clone(), GitTimeMachine::new(log))
}

fn tick(secs: i64) {
    NOW.fetch_add(secs, Ordering::SeqCst);
}

fn start(action: &str, summary: &str) -> OperationStart {
    OperationStart {
        action: action.into(),
        summary: summary.into(),
        source: OperationSource::App,
        actor: None,
        undoes: None,
    }
}

/// An operation whose change is made by `change` (real `git` stands in for kit steps).
fn operation(
    log: &GitOperationLog,
    dir: &Path,
    action: &str,
    change: impl FnOnce(&mut PendingOperation),
) -> Operation {
    tick(1);
    let mut p = log.begin(dir, start(action, action)).unwrap();
    change(&mut p);
    tick(1);
    log.finish(p, &format!("{action} done")).unwrap()
}

fn commit_all(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", message]);
}

fn edit(dir: &Path) {
    write(dir, "a.txt", "a changed\r\nwith crlf\r\n");
    std::fs::remove_file(dir.join("gone.txt")).unwrap();
    write(dir, "new/deep/c.txt", "untracked\n");
    write(dir, "debug.log", "ignored\n");
    write(dir, "staged.txt", "staged\n");
    git(dir, &["add", "staged.txt"]);
    write(dir, "staged.txt", "staged, then edited\n");
    chmod_x(&dir.join("dir/b.txt"));
    #[cfg(unix)]
    std::os::unix::fs::symlink("a.txt", dir.join("link")).unwrap();
}

#[test]
fn a1_every_operation_is_one_commit_on_the_oplog() {
    let f = fixture();
    let dir = &f.dir;
    let (log, _) = machine();
    let one = operation(&log, dir, "commit", |_| {
        write(dir, "one.txt", "1\n");
        commit_all(dir, "one");
    });
    let two = operation(&log, dir, "create-branch", |_| {
        git(dir, &["branch", "feature/x"]);
    });
    let refs_after_two = format!("ref: refs/heads/main HEAD\n{}", for_each_ref(dir));
    let three = operation(&log, dir, "switch", |_| {
        git(dir, &["switch", "-q", "feature/x"]);
    });

    let subjects = git(
        dir,
        &[
            "log",
            "--first-parent",
            "--format=%s",
            "refs/repotailor/oplog",
        ],
    );
    assert_eq!(
        subjects.lines().collect::<Vec<_>>(),
        [
            "switch: switch done",
            "create-branch: create-branch done",
            "commit: commit done"
        ]
    );
    let json = git(dir, &["show", "refs/repotailor/oplog:operation.json"]);
    let parsed: Operation = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed.id, three.id);
    assert_eq!(parsed.action, "switch");
    assert_eq!(
        git(dir, &["show", "refs/repotailor/oplog:refs"]),
        format!("ref: refs/heads/feature/x HEAD\n{}", for_each_ref(dir))
    );
    assert_eq!(
        git(dir, &["show", "refs/repotailor/oplog~1:refs"]),
        refs_after_two
    );
    // Second parent: the snapshot before, which its ref names (the first log commit has none).
    assert!(
        !run(
            dir,
            &["rev-parse", "--verify", "-q", "refs/repotailor/oplog~2^"]
        )
        .status
        .success()
    );
    let second = git(dir, &["rev-parse", "refs/repotailor/oplog^2"]);
    assert_eq!(
        second.trim(),
        git(dir, &["rev-parse", three.snapshot.as_deref().unwrap()]).trim()
    );
    // The refs it moved and the files it changed.
    assert!(one.refs.iter().any(|m| m.name == "refs/heads/main"));
    assert_eq!(one.files, vec!["/one.txt".to_owned()]);
    assert!(
        two.refs
            .iter()
            .any(|m| m.name == "refs/heads/feature/x" && m.before.is_none())
    );
    assert!(three.refs.iter().any(|m| m.name == "HEAD") || three.refs.is_empty());
    assert!(!dir.join(".git/repotailor/pending.json").exists());

    let listed: Vec<String> = log
        .list(dir, None, 10)
        .unwrap()
        .into_iter()
        .map(|o| o.id)
        .collect();
    assert_eq!(listed, [three.id.clone(), two.id.clone(), one.id.clone()]);
    let after: Vec<String> = log
        .list(dir, Some(&three.id), 1)
        .unwrap()
        .into_iter()
        .map(|o| o.id)
        .collect();
    assert_eq!(after, std::slice::from_ref(&two.id));
    assert_eq!(log.get(dir, &one.id).unwrap().unwrap().action, "commit");
    let repo = rpt_app::git::open(dir).unwrap();
    let tip = git(dir, &["rev-parse", "refs/repotailor/oplog"]);
    assert_eq!(read_operation(&repo, tip.trim()).unwrap().id, three.id);
    fsck_clean(dir);
}

#[test]
fn undoes_is_kept_and_a_second_begin_is_refused() {
    let f = fixture();
    let dir = &f.dir;
    let (log, _) = machine();
    let p = log.begin(dir, start("commit", "c")).unwrap();
    assert!(
        log.begin(dir, start("commit", "d")).is_err(),
        "one at a time"
    );
    let one = log.finish(p, "c").unwrap();
    let mut s = start("undo", "undo c");
    s.undoes = Some(one.id.clone());
    let p = log.begin(dir, s).unwrap();
    let undo = log.finish(p, "undone").unwrap();
    assert_eq!(undo.undoes.as_deref(), Some(one.id.as_str()));
}

#[test]
fn a2_snapshot_keeps_every_changed_and_untracked_file_byte_for_byte() {
    let f = fixture();
    let dir = &f.dir;
    let (_, tm) = machine();
    let mut settings = tm.settings(dir).unwrap();
    settings.max_file_bytes = 1000;
    tm.set_settings(dir, &settings).unwrap();
    edit(dir);
    write(dir, "big.bin", &"x".repeat(2000));
    let s = tm.snapshot(dir).unwrap();
    assert_eq!(s.reason, SnapshotReason::Manual);
    assert_eq!(s.skipped, vec!["/big.bin".to_owned()]);
    for path in [
        "/a.txt",
        "/gone.txt",
        "/new/deep/c.txt",
        "/staged.txt",
        "/dir/b.txt",
    ] {
        assert!(
            s.files.contains(&path.to_owned()),
            "{path} in {:?}",
            s.files
        );
    }
    let r = &s.reference;
    let show = |p: &str| {
        let out = run(dir, &["show", &format!("{r}:files/{p}")]);
        assert!(out.status.success(), "{p}");
        out.stdout
    };
    assert_eq!(show("a.txt"), b"a changed\r\nwith crlf\r\n");
    assert_eq!(show("new/deep/c.txt"), b"untracked\n");
    assert_eq!(show("staged.txt"), b"staged, then edited\n");
    let tree = git(dir, &["ls-tree", "-r", &format!("{r}:files")]);
    assert!(
        !tree.contains("gone.txt") && !tree.contains("debug.log") && !tree.contains("big.bin"),
        "{tree}"
    );
    #[cfg(unix)]
    {
        assert!(
            tree.contains("100755 blob") && tree.contains("\tdir/b.txt"),
            "{tree}"
        );
        assert!(
            tree.contains("120000 blob") && tree.contains("\tlink"),
            "{tree}"
        );
    }
    // `index/` is the index (stage 0): what `git write-tree` writes.
    let index_tree = git(dir, &["rev-parse", &format!("{r}:index")]);
    assert_eq!(index_tree.trim(), git(dir, &["write-tree"]).trim());
    let json = git(dir, &["show", &format!("{r}:snapshot.json")]);
    let parsed: rpt_app::timemachine::Snapshot = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed.id, s.id);
    assert_eq!(
        git(dir, &["rev-parse", &format!("{r}^")]).trim(),
        git(dir, &["rev-parse", "HEAD"]).trim()
    );

    // The timer takes none without a change, and one after a change.
    tick(10 * 60);
    assert!(
        rpt_app::timemachine::timer_snapshot(dir, clock())
            .unwrap()
            .is_none()
    );
    write(dir, "a.txt", "again\n");
    let t = rpt_app::timemachine::timer_snapshot(dir, clock())
        .unwrap()
        .unwrap();
    assert_eq!(t.reason, SnapshotReason::Timer);
    // Not before the interval is over.
    write(dir, "a.txt", "and again\n");
    tick(60);
    assert!(
        rpt_app::timemachine::timer_snapshot(dir, clock())
            .unwrap()
            .is_none()
    );
}

#[test]
fn a3_snapshot_changes_nothing_but_refs_repotailor() {
    let f = fixture();
    let dir = &f.dir;
    let (_, tm) = machine();
    edit(dir);
    let (seen_before, git_before) = (seen(dir), git_files_outside_own(dir));
    let porcelain = git(dir, &["status", "--porcelain"]);
    tm.snapshot(dir).unwrap();
    tick(1);
    tm.snapshot(dir).unwrap();
    assert_eq!(seen(dir), seen_before);
    assert_eq!(git_files_outside_own(dir), git_before);
    assert_eq!(git(dir, &["status", "--porcelain"]), porcelain);
    fsck_clean(dir);
}

#[test]
fn a4_restore_any_point_gives_that_state() {
    let f = fixture();
    let dir = &f.dir;
    let (log, tm) = machine();
    edit(dir);
    tick(1);
    let s0 = tm.snapshot(dir).unwrap();
    let at_s0 = seen(dir);
    let op = operation(&log, dir, "commit", |_| {
        commit_all(dir, "everything");
        git(dir, &["branch", "kept"]);
    });
    let after_op = seen(dir);
    // More work afterwards: a branch, a deleted file, a new file, a staged change.
    git(dir, &["switch", "-qc", "later"]);
    write(dir, "later.txt", "later\n");
    commit_all(dir, "later");
    write(dir, "untracked-late.txt", "late\n");
    std::fs::remove_file(dir.join("a.txt")).unwrap();
    let latest = seen(dir);

    // The preview names the ref moves and the files, and changes nothing.
    let plan = tm
        .restore_plan(dir, &RestorePoint::Snapshot { id: s0.id.clone() })
        .unwrap();
    assert_eq!(seen(dir), latest);
    assert!(
        plan.refs
            .iter()
            .any(|m| m.name == "refs/heads/later" && m.after.is_none())
    );
    assert!(plan.refs.iter().any(|m| m.name == "refs/heads/main"));
    for p in ["/a.txt", "/later.txt", "/untracked-late.txt"] {
        assert!(
            plan.files.iter().any(|x| x.path == p),
            "{p} in {:?}",
            plan.files
        );
    }
    assert!(plan.exact && plan.id.is_empty());
    assert!(!plan.graph.commits.is_empty());

    let r = tm
        .restore(dir, &RestorePoint::Snapshot { id: s0.id.clone() })
        .unwrap();
    assert_eq!(seen(dir), at_s0);
    assert_eq!(r.operation.action, "restore");
    assert!(r.reload);

    tick(1);
    tm.restore(
        dir,
        &RestorePoint::Operation {
            id: op.id.clone(),
            before: false,
        },
    )
    .unwrap();
    assert_eq!(seen(dir), after_op);

    tick(1);
    tm.restore(
        dir,
        &RestorePoint::Operation {
            id: op.id.clone(),
            before: true,
        },
    )
    .unwrap();
    assert_eq!(seen(dir), at_s0);

    // A restore is an operation: going back to the state before it gives the state after the
    // operation again.
    let last = log.list(dir, None, 1).unwrap().remove(0);
    tick(1);
    tm.restore(
        dir,
        &RestorePoint::Operation {
            id: last.id,
            before: true,
        },
    )
    .unwrap();
    assert_eq!(seen(dir), after_op);

    // Back to the very latest work.
    let before_first_restore = log
        .list(dir, None, 10)
        .unwrap()
        .into_iter()
        .rev()
        .find(|o| o.action == "restore")
        .unwrap();
    tick(1);
    tm.restore(
        dir,
        &RestorePoint::Operation {
            id: before_first_restore.id,
            before: true,
        },
    )
    .unwrap();
    assert_eq!(seen(dir), latest);
    fsck_clean(dir);
}

#[test]
fn a4_a_restore_with_work_edited_since_is_refused() {
    let f = fixture();
    let dir = &f.dir;
    let (_, tm) = machine();
    write(dir, "a.txt", "one\n");
    let s0 = tm.snapshot(dir).unwrap();
    write(dir, "a.txt", "two\n");
    // A restore checks against the snapshot it takes itself, so edits are safe in it.
    tick(1);
    tm.restore(dir, &RestorePoint::Snapshot { id: s0.id.clone() })
        .unwrap();
    assert_eq!(read(dir, "a.txt"), "one\n");
    let two = rpt_app::timemachine::snapshots(dir)
        .unwrap()
        .into_iter()
        .find(|s| s.reason == SnapshotReason::BeforeAction)
        .unwrap();
    // `restore_state` with an outdated expectation refuses and changes nothing.
    write(dir, "a.txt", "three\n");
    let now = seen(dir);
    let err = rpt_app::timemachine::restore_state(dir, &two.reference, &s0.reference).unwrap_err();
    assert!(err.to_string().contains("a.txt"), "{err}");
    assert_eq!(seen(dir), now);
}

#[test]
fn timeline_mixes_operations_and_snapshots_newest_first() {
    let f = fixture();
    let dir = &f.dir;
    let (log, tm) = machine();
    tick(1);
    let s = tm.snapshot(dir).unwrap();
    let op = operation(&log, dir, "commit", |_| {
        write(dir, "x.txt", "x\n");
        commit_all(dir, "x");
    });
    let page = tm
        .timeline(
            dir,
            &TimelineQuery {
                before: None,
                limit: 10,
            },
        )
        .unwrap();
    let kinds: Vec<String> = page
        .entries
        .iter()
        .map(|e| match e {
            TimelineEntry::Operation(o) => format!("op {}", o.id),
            TimelineEntry::Snapshot(x) => format!("snap {:?}", x.reason),
        })
        .collect();
    assert_eq!(
        kinds,
        [
            format!("op {}", op.id),
            "snap BeforeAction".into(),
            "snap Manual".into()
        ]
    );
    let older = tm
        .timeline(
            dir,
            &TimelineQuery {
                before: Some(s.time + 1),
                limit: 1,
            },
        )
        .unwrap();
    assert_eq!(older.entries.len(), 1);
    assert!(!older.more);
}

#[test]
fn a6_retention_removes_old_points_and_keeps_the_rest_restorable() {
    let f = fixture();
    let dir = &f.dir;
    let (log, tm) = machine();
    let day = 86_400;
    // Old: a snapshot, an operation (with its snapshot), a backup ref.
    write(dir, "a.txt", "old\n");
    tm.snapshot(dir).unwrap();
    let old_op = operation(&log, dir, "commit", |_| commit_all(dir, "old"));
    let head = git(dir, &["rev-parse", "HEAD"]);
    git(
        dir,
        &[
            "update-ref",
            &format!("refs/repotailor/backup/{}/main", clock()),
            head.trim(),
        ],
    );
    // New, 20 days later.
    tick(20 * day);
    write(dir, "a.txt", "new\n");
    let before_new = seen(dir);
    let new_snap = tm.snapshot(dir).unwrap();
    let new_op = operation(&log, dir, "commit", |_| commit_all(dir, "new"));
    let fresh_backup = format!("refs/repotailor/backup/{}/main", clock());
    git(dir, &["update-ref", &fresh_backup, "HEAD"]);

    let pruned = rpt_app::timemachine::prune(dir, 14, clock()).unwrap();
    assert_eq!(
        (pruned.snapshots, pruned.backups, pruned.operations),
        (2, 1, 1)
    );
    let ops = log.list(dir, None, 10).unwrap();
    assert_eq!(
        ops.iter().map(|o| o.id.clone()).collect::<Vec<_>>(),
        std::slice::from_ref(&new_op.id)
    );
    assert!(log.get(dir, &old_op.id).unwrap().is_none());
    assert_eq!(
        git(
            dir,
            &[
                "log",
                "--first-parent",
                "--format=%s",
                "refs/repotailor/oplog"
            ]
        )
        .trim(),
        "commit: commit done"
    );
    assert!(
        run(dir, &["rev-parse", "--verify", "-q", &fresh_backup])
            .status
            .success()
    );

    // The newest snapshot (the one before the newest operation) always stays, even when old.
    tick(30 * day);
    rpt_app::timemachine::prune(dir, 14, clock()).unwrap();
    let left = rpt_app::timemachine::snapshots(dir).unwrap();
    assert_eq!(left.len(), 1);
    assert!(log.list(dir, None, 10).unwrap().is_empty());

    // After `git gc --prune=now` every kept point is still restorable.
    git(dir, &["reflog", "expire", "--expire=now", "--all"]);
    git(dir, &["gc", "-q", "--prune=now"]);
    fsck_clean(dir);
    write(dir, "a.txt", "after gc\n");
    tm.restore(
        dir,
        &RestorePoint::Snapshot {
            id: left[0].id.clone(),
        },
    )
    .unwrap();
    assert_eq!(seen(dir), before_new);
    assert_ne!(left[0].id, new_snap.id);
}

#[test]
fn a7_settings_live_in_git_repotailor_config() {
    let f = fixture();
    let dir = &f.dir;
    let (log, tm) = machine();
    assert_eq!(tm.settings(dir).unwrap(), TimeMachineSettings::default());
    std::fs::create_dir_all(dir.join(".git/repotailor")).unwrap();
    std::fs::write(
        dir.join(".git/repotailor/config"),
        "[parking]\n\tenabled = false\n",
    )
    .unwrap();
    let off = TimeMachineSettings {
        enabled: false,
        interval_minutes: 1,
        keep_days: 3,
        max_file_bytes: 4096,
    };
    assert_eq!(tm.set_settings(dir, &off).unwrap(), off);
    let listed = git(dir, &["config", "-f", ".git/repotailor/config", "--list"]);
    for line in [
        "parking.enabled=false",
        "timemachine.enabled=false",
        "timemachine.intervalminutes=1",
        "timemachine.keepdays=3",
        "timemachine.maxfilebytes=4096",
    ] {
        assert!(listed.contains(line), "{line} in {listed}");
    }
    assert!(!git(dir, &["config", "--list", "--local"]).contains("timemachine"));
    let mut bad = off.clone();
    bad.interval_minutes = 0;
    assert!(tm.set_settings(dir, &bad).is_err());

    // Off: the timer takes none, an operation still takes its snapshot before.
    write(dir, "a.txt", "changed\n");
    tick(3600);
    assert!(
        rpt_app::timemachine::timer_snapshot(dir, clock())
            .unwrap()
            .is_none()
    );
    let op = operation(&log, dir, "commit", |_| commit_all(dir, "c"));
    assert!(op.snapshot.is_some());
    // Written by `git config` itself, read back.
    git(
        dir,
        &[
            "config",
            "-f",
            ".git/repotailor/config",
            "timeMachine.intervalMinutes",
            "7",
        ],
    );
    assert_eq!(tm.settings(dir).unwrap().interval_minutes, 7);
}

#[test]
fn a9_linked_worktrees_have_their_own_snapshots() {
    let f = fixture();
    let dir = &f.dir;
    let wt = dir.parent().unwrap().join("review-tree");
    git(
        dir,
        &[
            "worktree",
            "add",
            "-q",
            wt.to_str().unwrap(),
            "-b",
            "review",
        ],
    );
    let wt = tk_git::canonical(&wt).unwrap();
    let (log, tm) = machine();
    write(dir, "a.txt", "main work\n");
    write(&wt, "a.txt", "review work\n");
    let main_snap = tm.snapshot(dir).unwrap();
    let wt_snap = tm.snapshot(&wt).unwrap();
    assert_eq!(main_snap.worktree, "main");
    assert_eq!(wt_snap.worktree, "wt-review-tree");
    assert!(
        wt_snap
            .reference
            .starts_with("refs/repotailor/snapshots/wt-review-tree/")
    );
    let ids = |d: &Path| {
        rpt_app::timemachine::snapshots(d)
            .unwrap()
            .into_iter()
            .map(|s| s.reference)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(dir), std::slice::from_ref(&main_snap.reference));
    assert_eq!(ids(&wt), std::slice::from_ref(&wt_snap.reference));

    // Restoring in the linked tree leaves the main tree alone.
    let main_seen = disk(dir);
    write(&wt, "a.txt", "review, later\n");
    tick(1);
    tm.restore(
        &wt,
        &RestorePoint::Snapshot {
            id: wt_snap.id.clone(),
        },
    )
    .unwrap();
    assert_eq!(read(&wt, "a.txt"), "review work\n");
    assert_eq!(disk(dir), main_seen);
    let op = log.list(&wt, None, 1).unwrap().remove(0);
    assert_eq!(op.worktree, "wt-review-tree");
    assert!(log.list(dir, None, 10).unwrap().is_empty());
    // Ids are per working tree: the main tree's plan of the same id is its own snapshot.
    let plan = tm
        .restore_plan(
            dir,
            &RestorePoint::Snapshot {
                id: main_snap.id.clone(),
            },
        )
        .unwrap();
    assert!(plan.files.is_empty(), "{:?}", plan.files);
    assert!(
        git_dir(&wt).join("repotailor").is_dir(),
        "pending.json lives per working tree"
    );
}

#[test]
fn recovery_after_an_interrupted_operation() {
    let f = fixture();
    let dir = &f.dir;
    let (log, tm) = machine();
    write(dir, "a.txt", "work\n");
    let before = seen(dir);
    // A process begins, changes something and ends without finishing.
    let p = log
        .begin(dir, start("commit", "Commit everything"))
        .unwrap();
    commit_all(dir, "half");
    drop(p);
    let fresh = GitTimeMachine::new(Arc::new(GitOperationLog::with_clock(clock)));
    let rec = fresh.recovery(dir).unwrap().unwrap();
    assert_eq!(rec.summary, "Commit everything");
    assert!(rec.changed);
    assert!(
        tm.recovery(dir).unwrap().is_none(),
        "still running in its own process"
    );
    tick(1);
    let r = fresh
        .resolve_recovery(dir, RecoveryChoice::Back)
        .unwrap()
        .unwrap();
    assert_eq!(seen(dir), before);
    assert_eq!(r.operation.action, "restore");
    assert!(fresh.recovery(dir).unwrap().is_none());
    let ops = log.list(dir, None, 10).unwrap();
    assert!(
        ops.iter()
            .any(|o| o.interrupted && o.summary.starts_with("interrupted:"))
    );
    fsck_clean(dir);
}

/// What `git` shows of the parked changes (strand E's own refs).
fn parked(dir: &Path) -> String {
    git(
        dir,
        &[
            "for-each-ref",
            "--format=%(objectname) %(refname)",
            "refs/repotailor/parked/",
        ],
    )
}

#[test]
fn a4_restore_brings_parked_changes_back_and_snapshots_keep_them_reachable() {
    let f = fixture();
    let dir = &f.dir;
    let (_log, tm) = machine();
    // Parked changes as strand E writes them: a commit under refs/repotailor/parked/<worktree>/.
    write(dir, "a.txt", "parked work\n");
    git(dir, &["add", "a.txt"]);
    let tree = git(dir, &["write-tree"]);
    git(dir, &["reset", "-q"]);
    write(dir, "a.txt", "a\n");
    let parked_commit = git(
        dir,
        &["commit-tree", tree.trim(), "-p", "HEAD", "-m", "parked"],
    );
    git(
        dir,
        &[
            "update-ref",
            "refs/repotailor/parked/main/feature",
            parked_commit.trim(),
        ],
    );
    let with = parked(dir);
    let s0 = tm.snapshot(dir).unwrap();

    // Dropped and collected: only the snapshot still holds the commit.
    git(
        dir,
        &["update-ref", "-d", "refs/repotailor/parked/main/feature"],
    );
    git(dir, &["reflog", "expire", "--expire=now", "--all"]);
    git(dir, &["gc", "-q", "--prune=now"]);
    assert_eq!(parked(dir), "");
    tick(1);

    let point = RestorePoint::Snapshot { id: s0.id.clone() };
    let plan = tm.restore_plan(dir, &point).unwrap();
    assert!(
        plan.refs
            .iter()
            .any(|m| m.name == "refs/repotailor/parked/main/feature" && m.before.is_none()),
        "{:?}",
        plan.refs
    );
    let result = tm.restore(dir, &point).unwrap();
    assert_eq!(parked(dir), with, "the parked changes are back");
    assert!(
        result
            .operation
            .refs
            .iter()
            .any(|m| m.name == "refs/repotailor/parked/main/feature"),
        "the restore names the parked ref it moved"
    );
    fsck_clean(dir);

    // Taking the restore back removes them again.
    tick(1);
    tm.restore(
        dir,
        &RestorePoint::Operation {
            id: result.operation.id.clone(),
            before: true,
        },
    )
    .unwrap();
    assert_eq!(parked(dir), "");
}

static BACKWARDS: AtomicI64 = AtomicI64::new(0);

/// A clock that goes back once: 1_900_000_001, then 1_900_000_000 for ever after.
fn backwards() -> i64 {
    if BACKWARDS.fetch_add(1, Ordering::SeqCst) == 0 {
        1_900_000_001
    } else {
        1_900_000_000
    }
}

#[test]
fn operation_ids_are_unique_across_repositories_even_when_the_clock_goes_back() {
    // `step` and `finish` find the working tree by the id: two operations in different
    // repositories at the same time must never share one.
    let (a, b) = (fixture(), fixture());
    let log = GitOperationLog::with_clock(backwards);
    let pa = log.begin(&a.dir, start("commit", "a")).unwrap();
    let pb = log.begin(&b.dir, start("commit", "b")).unwrap();
    assert_ne!(pa.id, pb.id);
    let (ia, ib) = (pa.id.clone(), pb.id.clone());
    assert_eq!(log.finish(pb, "b").unwrap().id, ib);
    assert_eq!(log.finish(pa, "a").unwrap().id, ia);
    assert_eq!(log.list(&a.dir, None, 10).unwrap()[0].summary, "a");
    assert_eq!(log.list(&b.dir, None, 10).unwrap()[0].summary, "b");
}

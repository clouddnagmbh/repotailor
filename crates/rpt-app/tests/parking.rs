// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 2, strand E (gate points E-1 to E-5): switching branches without a stash. Real `git`
//! builds the repositories and is the witness (refs, index, status, stash list, every file's
//! bytes); the code under test never runs it. The operation log is a fake until strand A's lands.

#![allow(clippy::too_many_lines)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use rpt_app::AppError;
use rpt_app::oplog::{
    Operation, OperationLog, OperationResult, OperationStart, PendingOperation, Recovery,
    RecoveryChoice,
};
use rpt_app::parking::{GitParking, ParkingService, ParkingSettings};
use rpt_app::sync::Writer;
use tk_git::NoCredentials;
use tk_git_types::actions::{GitAction, GitBlockReason, GitUndoEntry};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .expect("git is installed");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim_end().to_owned()
}

fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The operation log, faked: remembers what it was told.
#[derive(Default)]
struct MemoryLog {
    ops: Mutex<Vec<Operation>>,
    seq: Mutex<u32>,
}

impl OperationLog for MemoryLog {
    fn begin(&self, _w: &Path, start: OperationStart) -> Result<PendingOperation, AppError> {
        let mut n = self.seq.lock().unwrap();
        *n += 1;
        Ok(PendingOperation {
            id: format!("1700000000-{n}"),
            start,
            time: 1_700_000_000,
            worktree: "main".into(),
            snapshot: None,
            kit_undo: Vec::new(),
        })
    }
    fn step(&self, p: &mut PendingOperation, undo: Option<&GitUndoEntry>) -> Result<(), AppError> {
        if let Some(u) = undo {
            p.kit_undo.push(u.id.clone());
        }
        Ok(())
    }
    fn finish(&self, p: PendingOperation, summary: &str) -> Result<Operation, AppError> {
        let op = Operation {
            id: p.id,
            action: p.start.action,
            summary: summary.to_owned(),
            time: 1_700_000_000,
            source: p.start.source,
            worktree: p.worktree,
            refs: Vec::new(),
            files: Vec::new(),
            snapshot: None,
            kit_undo: p.kit_undo,
            actor: None,
            undoes: None,
            undoable: true,
            interrupted: false,
            stale: None,
        };
        self.ops.lock().unwrap().push(op.clone());
        Ok(op)
    }
    fn list(&self, _: &Path, _: Option<&str>, _: u32) -> Result<Vec<Operation>, AppError> {
        Ok(self.ops.lock().unwrap().iter().rev().cloned().collect())
    }
    fn get(&self, _: &Path, id: &str) -> Result<Option<Operation>, AppError> {
        Ok(self
            .ops
            .lock()
            .unwrap()
            .iter()
            .find(|o| o.id == id)
            .cloned())
    }
    fn recovery(&self, _: &Path) -> Result<Option<Recovery>, AppError> {
        Ok(None)
    }
    fn resolve_recovery(
        &self,
        _: &Path,
        _: RecoveryChoice,
    ) -> Result<Option<OperationResult>, AppError> {
        Ok(None)
    }
}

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

/// A repository with `main` (a.txt, b.txt, c.txt, dir/d.txt) and `feature` one commit ahead
/// (changes a.txt and adds f.txt), checked out on `main`.
fn repo() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tk_git::canonical(tmp.path()).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "Ada"]);
    git(&dir, &["config", "user.email", "ada@example.org"]);
    write(&dir, "a.txt", "one\ntwo\nthree\nfour\nfive\n");
    write(&dir, "b.txt", "bee\n");
    write(&dir, "c.txt", "sea\n");
    write(&dir, "dir/d.txt", "dee\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "init"]);
    git(&dir, &["checkout", "-q", "-b", "feature"]);
    write(&dir, "a.txt", "one\ntwo\nthree\nfour\nFIVE\n");
    write(&dir, "f.txt", "eff\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "feature"]);
    git(&dir, &["checkout", "-q", "main"]);
    (tmp, dir)
}

/// Opens changes on `main`: a partly staged edit, a deletion, a new file, a staged new file.
fn make_changes(dir: &Path) {
    write(dir, "a.txt", "ONE\ntwo\nthree\nfour\nfive\n");
    git(dir, &["add", "a.txt"]);
    write(dir, "a.txt", "ONE\ntwo\nthree\nfour\nfive\nsix\n");
    std::fs::remove_file(dir.join("b.txt")).unwrap();
    write(dir, "new/n.txt", "new\n");
    write(dir, "s.txt", "staged\n");
    git(dir, &["add", "s.txt"]);
}

/// What a user sees (invariant 2): refs without RepoTailor's own, `HEAD`, the index, status, the
/// stash list and every working file byte by byte.
fn state(dir: &Path) -> String {
    let refs: Vec<String> = git(dir, &["for-each-ref", "--format=%(refname) %(objectname)"])
        .lines()
        .filter(|l| !l.starts_with("refs/repotailor/"))
        .map(str::to_owned)
        .collect();
    let mut files = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.file_name().unwrap() == ".git" {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else {
                files.insert(
                    p.strip_prefix(dir).unwrap().to_string_lossy().into_owned(),
                    std::fs::read(&p).unwrap(),
                );
            }
        }
    }
    format!(
        "refs: {refs:#?}\nHEAD: {}\nindex:\n{}\nstatus:\n{}\nstash:\n{}\nfiles: {files:?}",
        git(dir, &["symbolic-ref", "-q", "HEAD"]),
        git(dir, &["ls-files", "-s"]),
        git(dir, &["status", "--porcelain=v2", "--untracked-files=all"]),
        git(dir, &["stash", "list"]),
    )
}

fn parked_refs(dir: &Path) -> Vec<String> {
    git(
        dir,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/repotailor/parked",
        ],
    )
    .lines()
    .map(str::to_owned)
    .collect()
}

#[test]
fn e1_switching_parks_and_brings_back_byte_for_byte() {
    let (_t, dir) = repo();
    let (w, log) = (writer(), MemoryLog::default());
    let p = GitParking::new(&w, &log);
    make_changes(&dir);
    let before = state(&dir);

    // The plan no longer says "blocked": it says what it parks.
    let plan = w
        .plan(
            &dir,
            &GitAction::Switch {
                target: "feature".into(),
            },
        )
        .unwrap();
    assert!(plan.blocked.is_none(), "{:?}", plan.blocked);
    assert!(
        plan.steps.iter().any(|s| s.contains("Parks 4 changes")),
        "{:?}",
        plan.steps
    );

    let out = p.switch(&dir, "feature").unwrap();
    let parked = out.parked.expect("parked");
    assert_eq!(parked.branch, "main");
    assert_eq!(parked.reference, "refs/repotailor/parked/main/main");
    assert_eq!(
        parked.files,
        ["/a.txt", "/b.txt", "/new/n.txt", "/s.txt"],
        "{parked:?}"
    );
    assert!(out.restored.is_none() && out.conflicts.is_empty());
    // The target is checked out clean, the stash list is empty, the ref is there.
    assert_eq!(git(&dir, &["symbolic-ref", "HEAD"]), "refs/heads/feature");
    assert_eq!(git(&dir, &["status", "--porcelain=v1"]), "");
    assert_eq!(git(&dir, &["stash", "list"]), "");
    assert_eq!(git(&dir, &["rev-parse", &parked.reference]), parked.commit);
    // `git stash show -p` reads the parked changes.
    let shown = git(&dir, &["stash", "show", "-p", &parked.reference]);
    assert!(shown.contains("+ONE") && shown.contains("-bee"), "{shown}");
    assert_eq!(out.result.operation.action, "switch-parked");
    assert_eq!(log.ops.lock().unwrap().len(), 1);

    // Back: the same bytes, the same index.
    let back = p.switch(&dir, "main").unwrap();
    assert_eq!(back.restored.expect("restored").commit, parked.commit);
    assert_eq!(state(&dir), before);
    assert!(parked_refs(&dir).is_empty());
}

#[test]
fn e1_the_writer_seam_switches_with_parking() {
    let (_t, dir) = repo();
    let w = writer();
    make_changes(&dir);
    let before = state(&dir);
    w.checkout(&dir, "feature").unwrap();
    assert_eq!(git(&dir, &["status", "--porcelain=v1"]), "");
    assert_eq!(parked_refs(&dir).len(), 1);
    w.checkout(&dir, "main").unwrap();
    assert_eq!(state(&dir), before);
}

#[test]
fn e1_branch_names_with_slashes_and_percent_do_not_collide() {
    let (_t, dir) = repo();
    let (w, log) = (writer(), MemoryLog::default());
    let p = GitParking::new(&w, &log);
    git(&dir, &["checkout", "-q", "-b", "x/y%z"]);
    git(&dir, &["branch", "x%2Fy%25z", "main"]);
    write(&dir, "a.txt", "mine\n");
    let out = p.switch(&dir, "main").unwrap();
    assert_eq!(
        out.parked.unwrap().reference,
        "refs/repotailor/parked/main/x%2Fy%25z"
    );
    write(&dir, "b.txt", "mine too\n");
    let out = p.switch(&dir, "x%2Fy%25z").unwrap();
    assert_eq!(
        out.parked.unwrap().reference,
        "refs/repotailor/parked/main/main"
    );
    assert_eq!(parked_refs(&dir).len(), 2);
}

#[test]
fn e2_a_conflicting_return_keeps_the_parked_changes() {
    let (_t, dir) = repo();
    let (w, log) = (writer(), MemoryLog::default());
    let p = GitParking::new(&w, &log);
    // Park on main, then let main move with a change to a.txt made on another branch's tip.
    write(&dir, "a.txt", "mine\ntwo\nthree\nfour\nfive\n");
    let parked = p.switch(&dir, "feature").unwrap().parked.unwrap();
    // main gets a conflicting commit: use a worktree-free trick, commit on main from feature.
    git(&dir, &["branch", "-f", "scratch", "main"]);
    git(&dir, &["checkout", "-q", "scratch"]);
    write(&dir, "a.txt", "theirs\ntwo\nthree\nfour\nfive\n");
    git(&dir, &["commit", "-q", "-am", "theirs"]);
    git(&dir, &["branch", "-f", "main", "scratch"]);
    git(&dir, &["checkout", "-q", "feature"]);
    git(&dir, &["branch", "-q", "-D", "scratch"]);

    let out = p.switch(&dir, "main").unwrap();
    // The switch happened, the parked changes did not come back and are exactly as before.
    assert_eq!(git(&dir, &["symbolic-ref", "HEAD"]), "refs/heads/main");
    assert_eq!(out.conflicts, ["/a.txt"]);
    assert!(out.restored.is_none());
    assert_eq!(git(&dir, &["status", "--porcelain=v1"]), "");
    assert_eq!(git(&dir, &["rev-parse", &parked.reference]), parked.commit);
    assert_eq!(git(&dir, &["stash", "list"]), "");
    assert!(
        out.result.message.contains("a.txt") && out.result.message.contains("stay parked"),
        "{}",
        out.result.message
    );
    // By hand it still refuses, in plain words, and nothing changes.
    let e = p.unpark(&dir, "main").unwrap_err();
    assert!(e.to_string().contains("a.txt"), "{e}");
    assert_eq!(git(&dir, &["rev-parse", &parked.reference]), parked.commit);
    assert_eq!(git(&dir, &["status", "--porcelain=v1"]), "");
}

#[test]
fn e2_a_moved_branch_brings_the_changes_back_three_way() {
    let (_t, dir) = repo();
    let (w, log) = (writer(), MemoryLog::default());
    let p = GitParking::new(&w, &log);
    write(&dir, "a.txt", "mine\ntwo\nthree\nfour\nfive\n");
    write(&dir, "mine.txt", "new\n");
    p.switch(&dir, "feature").unwrap();
    git(&dir, &["branch", "-f", "scratch", "main"]);
    git(&dir, &["checkout", "-q", "scratch"]);
    write(&dir, "a.txt", "one\ntwo\nthree\nfour\nfive\nsix\n");
    git(&dir, &["commit", "-q", "-am", "main moves"]);
    git(&dir, &["branch", "-f", "main", "scratch"]);
    git(&dir, &["checkout", "-q", "feature"]);
    git(&dir, &["branch", "-q", "-D", "scratch"]);

    let out = p.switch(&dir, "main").unwrap();
    assert!(out.restored.is_some() && out.conflicts.is_empty());
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt")).unwrap(),
        "mine\ntwo\nthree\nfour\nfive\nsix\n"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("mine.txt")).unwrap(),
        "new\n"
    );
    assert!(parked_refs(&dir).is_empty());
    assert_eq!(git(&dir, &["stash", "list"]), "");
}

#[test]
fn e3_the_parked_switch_is_one_undoable_operation() {
    let (_t, dir) = repo();
    let (w, log) = (writer(), MemoryLog::default());
    let p = GitParking::new(&w, &log);
    make_changes(&dir);
    let before = state(&dir);
    let out = p.switch(&dir, "feature").unwrap();
    assert_eq!(log.ops.lock().unwrap().len(), 1, "one operation");
    p.undo_operation(&dir, &out.result.operation).unwrap();
    assert_eq!(state(&dir), before);
    assert!(parked_refs(&dir).is_empty());

    // The way back is one operation, too, and its undo gives the state before it.
    let out = p.switch(&dir, "feature").unwrap();
    let on_feature = state(&dir);
    let back = p.switch(&dir, "main").unwrap();
    assert!(back.restored.is_some());
    assert_eq!(log.ops.lock().unwrap().len(), 3);
    p.undo_operation(&dir, &back.result.operation).unwrap();
    assert_eq!(state(&dir), on_feature);
    assert_eq!(parked_refs(&dir).len(), 1);
    // And once more forward: the same bytes come back.
    p.switch(&dir, "main").unwrap();
    assert_eq!(state(&dir), before);
    let _ = out;
}

#[test]
fn e3_existing_stashes_survive_a_parked_switch_and_its_undo() {
    let (_t, dir) = repo();
    let (w, log) = (writer(), MemoryLog::default());
    let p = GitParking::new(&w, &log);
    write(&dir, "b.txt", "stashed by hand\n");
    git(&dir, &["stash", "-q"]);
    make_changes(&dir);
    let before = state(&dir);
    let out = p.switch(&dir, "feature").unwrap();
    assert_eq!(git(&dir, &["stash", "list"]).lines().count(), 1);
    let back = p.switch(&dir, "main").unwrap();
    assert_eq!(state(&dir), before);
    p.undo_operation(&dir, &back.result.operation).unwrap();
    p.undo_operation(&dir, &out.result.operation).unwrap();
    assert_eq!(state(&dir), before);
}

#[test]
fn e4_parking_off_behaves_like_wave_1() {
    let (_t, dir) = repo();
    let (w, log) = (writer(), MemoryLog::default());
    let p = GitParking::new(&w, &log);
    assert!(p.settings(&dir).unwrap().enabled);
    assert!(
        !p.set_settings(&dir, &ParkingSettings { enabled: false })
            .unwrap()
            .enabled
    );
    assert_eq!(
        git(
            &dir,
            &["config", "-f", ".git/repotailor/config", "parking.enabled"]
        ),
        "false"
    );
    // a.txt differs on feature: the switch is blocked by the changes, as in wave 1.
    write(&dir, "a.txt", "mine\ntwo\nthree\nfour\nfive\n");
    let before = state(&dir);
    let plan = w
        .plan(
            &dir,
            &GitAction::Switch {
                target: "feature".into(),
            },
        )
        .unwrap();
    assert_eq!(
        plan.blocked.map(|b| b.reason),
        Some(GitBlockReason::LocalChanges)
    );
    assert!(w.checkout(&dir, "feature").is_err());
    assert!(p.switch(&dir, "feature").is_err());
    assert_eq!(state(&dir), before);
    assert!(parked_refs(&dir).is_empty());
    assert_eq!(log.ops.lock().unwrap().len(), 0);
    // On again: the setting is stored in Git's config format and nothing else was written.
    p.set_settings(&dir, &ParkingSettings { enabled: true })
        .unwrap();
    assert!(p.switch(&dir, "feature").is_ok());
    assert!(!git(&dir, &["config", "--local", "--list"]).contains("parking"));
}

#[test]
fn e4_a_change_that_does_not_overlap_is_carried_when_parking_is_off() {
    let (_t, dir) = repo();
    let w = writer();
    let log = MemoryLog::default();
    let p = GitParking::new(&w, &log);
    p.set_settings(&dir, &ParkingSettings { enabled: false })
        .unwrap();
    write(&dir, "dir/d.txt", "mine\n");
    w.checkout(&dir, "feature").unwrap();
    assert_eq!(git(&dir, &["status", "--porcelain=v1"]), " M dir/d.txt");
    assert!(parked_refs(&dir).is_empty());
}

#[test]
fn e5_parked_changes_are_listed_brought_back_and_dropped_safely() {
    let (_t, dir) = repo();
    let (w, log) = (writer(), MemoryLog::default());
    let p = GitParking::new(&w, &log);
    assert!(p.parked(&dir).unwrap().is_empty());
    make_changes(&dir);
    let before = state(&dir);
    p.switch(&dir, "feature").unwrap();

    let list = p.parked(&dir).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].branch, "main");
    assert!(!list[0].orphaned);
    assert_eq!(list[0].worktree, "main");
    assert_eq!(list[0].files.len(), 4);

    // By hand: bring main's changes onto another branch's clean copy? Here: back where they are.
    git(&dir, &["checkout", "-q", "main"]);
    let r = p.unpark(&dir, "main").unwrap();
    assert!(r.reload && r.operation.action == "unpark");
    assert_eq!(state(&dir), before);
    assert!(p.parked(&dir).unwrap().is_empty());

    // A deleted branch's parked changes are still listed (orphaned) and can be dropped.
    git(&dir, &["checkout", "-q", "-b", "gone"]);
    write(&dir, "c.txt", "gone work\n");
    p.switch(&dir, "main").unwrap();
    let list = p.parked(&dir).unwrap();
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].branch, "gone");
    git(&dir, &["branch", "-q", "-D", "gone"]);
    let list = p.parked(&dir).unwrap();
    assert!(list[0].orphaned, "{list:?}");
    let commit = list[0].commit.clone();
    // Dropping leaves the changes reachable from a backup ref.
    assert!(!git(&dir, &["for-each-ref", "refs/repotailor/backup"]).contains("parked-gone"));
    let ops = log.ops.lock().unwrap().len();
    assert!(p.drop_parked(&dir, "gone").unwrap().is_empty());
    assert_eq!(log.ops.lock().unwrap().len(), ops + 1);
    assert!(parked_refs(&dir).is_empty());
    let backups = git(&dir, &["for-each-ref", "refs/repotailor/backup"]);
    assert!(
        backups.contains(&commit) && backups.contains("parked-gone"),
        "{backups}"
    );
    let shown = git(&dir, &["stash", "show", "-p", &commit]);
    assert!(shown.contains("gone work"), "{shown}");
}

#[test]
fn e5_parked_changes_wait_for_the_branch_that_already_has_some() {
    let (_t, dir) = repo();
    let (w, log) = (writer(), MemoryLog::default());
    let p = GitParking::new(&w, &log);
    write(&dir, "a.txt", "mine\ntwo\nthree\nfour\nfive\n");
    p.switch(&dir, "feature").unwrap();
    // main's parked changes conflict, so they stay; now main gets new work and cannot be left.
    git(&dir, &["branch", "-f", "scratch", "main"]);
    git(&dir, &["checkout", "-q", "scratch"]);
    write(&dir, "a.txt", "theirs\ntwo\nthree\nfour\nfive\n");
    git(&dir, &["commit", "-q", "-am", "theirs"]);
    git(&dir, &["branch", "-f", "main", "scratch"]);
    git(&dir, &["checkout", "-q", "main"]);
    git(&dir, &["branch", "-q", "-D", "scratch"]);
    write(&dir, "b.txt", "new work\n");
    let before = state(&dir);
    let plan = w
        .plan(
            &dir,
            &GitAction::Switch {
                target: "feature".into(),
            },
        )
        .unwrap();
    let blocked = plan.blocked.expect("blocked");
    assert!(
        blocked.message.contains("already parked"),
        "{}",
        blocked.message
    );
    assert!(p.switch(&dir, "feature").is_err());
    assert_eq!(state(&dir), before);
}

#[test]
fn a_linked_working_tree_has_its_own_parked_changes() {
    let (_t, dir) = repo();
    let other = tempfile::tempdir().unwrap();
    let linked = tk_git::canonical(other.path()).unwrap().join("linked-wt");
    git(
        &dir,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "lw",
            linked.to_str().unwrap(),
        ],
    );
    let (w, log) = (writer(), MemoryLog::default());
    let p = GitParking::new(&w, &log);
    write(&linked, "a.txt", "linked work\n");
    let out = p.switch(&linked, "feature").unwrap();
    assert_eq!(
        out.parked.unwrap().reference,
        "refs/repotailor/parked/wt-linked-wt/lw"
    );
    assert!(p.parked(&dir).unwrap().is_empty());
    assert_eq!(p.parked(&linked).unwrap().len(), 1);
}

#[test]
fn parked_data_stays_under_refs_repotailor_and_git_repotailor() {
    let (_t, dir) = repo();
    let (w, log) = (writer(), MemoryLog::default());
    let p = GitParking::new(&w, &log);
    make_changes(&dir);
    p.switch(&dir, "feature").unwrap();
    git(&dir, &["fsck", "--no-dangling", "--strict"]);
    for line in git(&dir, &["for-each-ref", "--format=%(refname)"]).lines() {
        assert!(
            line.starts_with("refs/heads/") || line.starts_with("refs/repotailor/"),
            "{line}"
        );
    }
}

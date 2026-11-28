// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Gate point A-5 of wave 2 (docs/wellen/welle-2.md): a process that ends in the middle of an
//! operation leaves a state that can be recovered. The child `examples/crash_action.rs` runs an
//! operation and (a) aborts at every `crash_point` (`GT_CRASH_AT`, debug builds) or (b) is
//! killed (`SIGKILL`/`TerminateProcess`) after a random wait during a switch over 5 000 files.
//! On the next open `recovery()` names the operation; "back" gives the state before exactly,
//! "keep" logs it as interrupted; `git fsck` finds nothing missing.

mod tm_support;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use gt_app::oplog::{CRASH_ENV, GitOperationLog, OperationLog, RecoveryChoice};
use gt_app::timemachine::{GitTimeMachine, TimeMachineService};
use tm_support::*;

/// The child: built next to this test by `cargo test` (examples are built with the tests).
fn child_binary() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let dir = exe.parent().unwrap().parent().unwrap().join("examples");
    let bin = dir.join(format!("crash_action{}", std::env::consts::EXE_SUFFIX));
    if !bin.exists() {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let status = Command::new(cargo)
            .args(["build", "-p", "gt-app", "--example", "crash_action"])
            .status()
            .unwrap();
        assert!(status.success());
    }
    bin
}

fn child(dir: &Path, mode: &str, arg: &str, crash: Option<&str>) -> Command {
    let mut c = Command::new(child_binary());
    c.arg(dir).arg(mode).arg(arg);
    c.env("GIT_CONFIG_GLOBAL", "/dev/null");
    c.env("GIT_CONFIG_SYSTEM", "/dev/null");
    match crash {
        Some(step) => c.env(CRASH_ENV, step),
        None => c.env_remove(CRASH_ENV),
    };
    c
}

/// `main` and `big` differ in every one of `n` files; a local change and an untracked file
/// are carried along by the switch.
fn many_files(n: usize) -> Fixture {
    let f = fixture();
    let dir = &f.dir;
    for i in 0..n {
        write(
            dir,
            &format!("f/{:02}/{i:05}.txt", i % 50),
            &format!("main {i}\n"),
        );
    }
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", "many"]);
    git(dir, &["switch", "-qc", "big"]);
    for i in 0..n {
        write(
            dir,
            &format!("f/{:02}/{i:05}.txt", i % 50),
            &format!("big {i}\n"),
        );
    }
    write(dir, "only-big.txt", "big\n");
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", "big"]);
    git(dir, &["switch", "-q", "main"]);
    write(dir, "a.txt", "local change\n");
    write(dir, "notes.txt", "untracked\n");
    f
}

fn log() -> GitOperationLog {
    GitOperationLog::default()
}

/// What every interrupted run is checked for after its recovery.
fn check_recovered(dir: &Path, before: &str, point: &str, choice: RecoveryChoice) {
    let log = log();
    let rec = log.recovery(dir).unwrap();
    if point == "finish:logged" {
        // The log commit was written: only the clean-up was missing, it is done on open.
        assert!(rec.is_none(), "{point}: {rec:?}");
        assert!(!git_dir(dir).join("gittailor/pending.json").exists());
        assert!(!log.list(dir, None, 1).unwrap()[0].interrupted);
        fsck_clean(dir);
        return;
    }
    let rec = rec.unwrap_or_else(|| panic!("{point}: recovery names the operation"));
    assert!(rec.snapshot.is_some(), "{point}");
    let at_crash = seen(dir);
    let tm = GitTimeMachine::new(std::sync::Arc::new(log));
    let result = tm.resolve_recovery(dir, choice).unwrap().unwrap();
    match choice {
        RecoveryChoice::Back => {
            assert_eq!(seen(dir), before, "{point}: back gives the state before");
            assert_eq!(result.operation.action, "restore");
        }
        RecoveryChoice::Keep => {
            assert_eq!(seen(dir), at_crash, "{point}: keep changes nothing");
            assert!(result.operation.interrupted, "{point}");
        }
    }
    let ops = GitOperationLog::default().list(dir, None, 5).unwrap();
    assert!(
        ops.iter().any(|o| o.id == rec.id && o.interrupted),
        "{point}: logged as interrupted"
    );
    assert!(tm.recovery(dir).unwrap().is_none());
    assert!(!git_dir(dir).join("index.lock").exists());
    fsck_clean(dir);
}

#[test]
fn a5_a_killed_process_leaves_a_recoverable_state_at_every_crash_point() {
    if !cfg!(debug_assertions) {
        return; // crash points exist in debug builds only
    }
    let switch_points = [
        "begin",
        "kit:before",
        "kit:after",
        "step",
        "finish:commit",
        "finish:logged",
    ];
    for point in switch_points {
        for choice in [RecoveryChoice::Back, RecoveryChoice::Keep] {
            let f = many_files(40);
            let before = seen(&f.dir);
            let out = child(&f.dir, "switch", "big", Some(point))
                .output()
                .unwrap();
            assert!(!out.status.success(), "{point}: the child ended there");
            check_recovered(&f.dir, &before, point, choice);
        }
    }
    let restore_points = [
        "begin",
        "restore:before",
        "restore:after",
        "finish:commit",
        "finish:logged",
    ];
    for point in restore_points {
        for choice in [RecoveryChoice::Back, RecoveryChoice::Keep] {
            let f = many_files(40);
            let tm = GitTimeMachine::default();
            let snap = tm.snapshot(&f.dir).unwrap();
            git(&f.dir, &["switch", "-q", "big"]);
            write(&f.dir, "later.txt", "later\n");
            let before = seen(&f.dir);
            let out = child(&f.dir, "restore", &snap.id, Some(point))
                .output()
                .unwrap();
            assert!(!out.status.success(), "{point}: the child ended there");
            check_recovered(&f.dir, &before, point, choice);
        }
    }
}

/// A small deterministic generator (the gate wants a fixed seed).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
}

#[test]
fn a5_a_hard_kill_during_a_switch_over_5000_files_is_recoverable() {
    // How long an uninterrupted switch takes here.
    let f = many_files(5000);
    let t = Instant::now();
    let out = child(&f.dir, "switch", "big", None).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let full = t.elapsed();
    drop(f);

    let mut rng = Lcg(0x5eed_2026);
    let mut recovered = 0;
    // Three rounds, and more (up to eight) while none has landed inside the operation: under
    // load a run takes much longer or shorter than the measured one.
    for round in 0..8 {
        if round >= 3 && recovered > 0 {
            break;
        }
        let f = many_files(5000);
        let before = seen(&f.dir);
        // Even rounds: somewhere in the middle (20 % … 80 % of a full run). Odd rounds: as soon as
        // the write-ahead record exists, plus up to 30 % of a full run, so that a kill lands
        // inside the operation even when load makes the measured time a poor guess.
        let fraction = (rng.next() % 600) as f64 / 1000.0;
        let pending = f.dir.join(".git/gittailor/pending.json");
        let mut c = child(&f.dir, "switch", "big", None).spawn().unwrap();
        if round % 2 == 0 {
            std::thread::sleep(full.mul_f64(0.2 + fraction));
        } else {
            let deadline = Instant::now() + full * 20 + Duration::from_secs(5);
            while !pending.exists()
                && Instant::now() < deadline
                && c.try_wait().unwrap().is_none()
            {
                std::thread::sleep(Duration::from_millis(1));
            }
            std::thread::sleep(full.mul_f64(fraction / 2.0));
        }
        let _ = c.kill(); // SIGKILL on Unix, TerminateProcess on Windows
        let status = c.wait().unwrap();
        let log = log();
        match log.recovery(&f.dir).unwrap() {
            Some(rec) => {
                recovered += 1;
                assert_eq!(rec.action, "switch");
                let tm = GitTimeMachine::new(std::sync::Arc::new(log));
                tm.resolve_recovery(&f.dir, RecoveryChoice::Back).unwrap();
                assert_eq!(
                    seen(&f.dir),
                    before,
                    "round {round}: back gives the state before"
                );
            }
            None if status.success() => {
                assert_eq!(
                    read(&f.dir, "only-big.txt"),
                    "big\n",
                    "round {round}: it finished"
                );
            }
            None if seen(&f.dir) == before => {
                // Killed before the write-ahead record: nothing changed.
            }
            None => {
                // Killed after the operation was finished and logged, before the process exited.
                assert_eq!(
                    read(&f.dir, "only-big.txt"),
                    "big\n",
                    "round {round}: killed after it finished"
                );
                let ops = log.list(&f.dir, None, 1).unwrap();
                assert!(
                    ops.first()
                        .is_some_and(|o| o.action == "switch" && !o.interrupted),
                    "round {round}: a changed repository without a recovery is a finished switch"
                );
            }
        }
        fsck_clean(&f.dir);
    }
    assert!(
        recovered > 0 || full < Duration::from_millis(30),
        "at least one kill landed inside the operation (a full switch takes {full:?})"
    );
}

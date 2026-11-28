// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The child process of the crash test (gate point A-5, `tests/crash.rs`): runs one operation
//! through the operation log and ends where `RPT_CRASH_AT` says (debug builds), or wherever the
//! test kills it.
//!
//! `crash_action <worktree> switch <branch>`: the kit's `Switch` to `<branch>` as one operation.
//! `crash_action <worktree> restore <snapshot id>`: restoring a snapshot (a time machine
//! operation of its own).

use std::path::PathBuf;

use rpt_app::oplog::{OperationLog, OperationSource, OperationStart, crash_point};
use rpt_app::timemachine::{GitTimeMachine, RestorePoint, TimeMachineService, operation_log};
use tk_git::{ActionOptions, NoCredentials};
use tk_git_types::actions::GitAction;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (worktree, mode, arg) = match args.as_slice() {
        [_, w, m, a] => (PathBuf::from(w), m.as_str(), a.clone()),
        _ => {
            eprintln!("usage: crash_action <worktree> switch|restore <arg>");
            std::process::exit(2);
        }
    };
    let log = operation_log();
    match mode {
        "switch" => {
            let mut pending = log
                .begin(
                    &worktree,
                    OperationStart {
                        action: "switch".into(),
                        summary: format!("Switch to {arg}"),
                        source: OperationSource::App,
                        actor: None,
                        undoes: None,
                    },
                )
                .expect("begin");
            crash_point("kit:before");
            let repo = rpt_app::git::open(&worktree).expect("open");
            let result = repo
                .apply(
                    &GitAction::Switch {
                        target: arg.clone(),
                    },
                    &ActionOptions {
                        unsaved: false,
                        credentials: &NoCredentials,
                        identity: None,
                    },
                )
                .expect("switch");
            crash_point("kit:after");
            log.step(&mut pending, result.undo.as_ref()).expect("step");
            log.finish(pending, &format!("Switched to {arg}"))
                .expect("finish");
        }
        "restore" => {
            GitTimeMachine::new(log)
                .restore(&worktree, &RestorePoint::Snapshot { id: arg })
                .expect("restore");
        }
        other => {
            eprintln!("unknown mode {other}");
            std::process::exit(2);
        }
    }
    println!("done");
}

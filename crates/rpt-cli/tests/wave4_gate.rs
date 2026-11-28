// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! W4-3 for the CLI (docs/wellen/welle-4.md): the writes of `repotailor` that wave 4 brings
//! (`run "<git command>"`, `maintenance cleanup`) are each one operation with the source `cli`
//! and a snapshot before it, shown in the timeline and taken back by `repotailor undo`; the plan
//! of a write without `--yes` and an answer of "no" change nothing. The same commands in the app
//! are covered in `crates/rpt-app/tests/wave4_gate.rs`.

mod common;

use common::{bytes_of, cli, git, repo};
use serde_json::Value;

fn operations(wt: &std::path::Path) -> Vec<Value> {
    let out = cli(wt, &["timeline", "--json"], "");
    serde_json::from_str::<Value>(&out.out).unwrap()["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "operation")
        .cloned()
        .collect()
}

/// What `git` itself reports as the state (refs, HEAD, index, status), plus the working files.
fn state(wt: &std::path::Path) -> String {
    format!(
        "{}{}{}{:?}",
        git(
            wt,
            &[
                "for-each-ref",
                "--format=%(objectname) %(refname)",
                "refs/heads",
                "refs/tags"
            ]
        ),
        git(wt, &["rev-parse", "HEAD"]),
        git(wt, &["status", "--porcelain=v2", "--branch"]),
        bytes_of(wt)
            .into_iter()
            .filter(|(p, _)| !p.starts_with(".git"))
            .collect::<Vec<_>>()
    )
}

#[test]
fn w4_3_cli_writes_are_operations_with_source_cli_and_undo() {
    let (_d, wt) = repo();
    git(&wt, &["branch", "stale"]);
    git(&wt, &["tag", "v0"]);

    for (args, expect_action) in [
        (vec!["run", "git switch -c topic", "--yes"], "create-branch"),
        (vec!["run", "git tag v9", "--yes"], "tag"),
        (vec!["maintenance", "cleanup", "stale", "--yes"], "cleanup"),
    ] {
        let before = state(&wt);
        let n = operations(&wt).len();

        // Without `--yes` and without an answer nothing happens.
        let mut no = args.clone();
        no.retain(|a| *a != "--yes");
        let r = cli(&wt, &no, "n\n");
        assert_eq!(r.code, 1, "{args:?}: {}", r.err);
        assert_eq!(state(&wt), before, "{args:?}: refused, nothing changed");
        assert_eq!(operations(&wt).len(), n);

        let r = cli(&wt, &args, "");
        assert_eq!(r.code, 0, "{args:?}: {}", r.err);
        let ops = operations(&wt);
        assert_eq!(ops.len(), n + 1, "{args:?}: exactly one entry");
        let op = &ops[0];
        assert_eq!(op["source"], "cli", "{args:?}");
        assert!(op["snapshot"].is_string(), "{args:?}: a snapshot before it");
        assert!(
            op["action"].as_str().unwrap().contains(expect_action),
            "{args:?}: {}",
            op["action"]
        );
        assert_ne!(state(&wt), before, "{args:?}: it did something");

        let u = cli(&wt, &["undo", "--yes"], "");
        assert_eq!(u.code, 0, "{args:?}: {}", u.err);
        assert_eq!(state(&wt), before, "{args:?}: undo gives the state before");
        // Undo is an operation of the CLI, too; put the next round on a clean slate by
        // redoing nothing: the next command starts from `before`.
        assert_eq!(operations(&wt)[0]["source"], "cli");
    }
}

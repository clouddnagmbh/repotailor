// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! F-1 (help, exit codes), F-3 (writes: plan, confirmation, operation with source `cli`) and
//! F-6 (no network of its own).

mod common;

use common::{cli, git, repo};
use serde_json::Value;

#[test]
fn f1_help_version_and_every_subcommand_help() {
    let (_d, wt) = repo();
    let help = cli(&wt, &["--help"], "");
    assert_eq!(help.code, 0);
    assert!(cli(&wt, &["--version"], "").out.starts_with("repotailor "));
    for c in rpt_cli::COMMANDS {
        assert!(help.out.contains(c.name), "{}", c.name);
        let h = cli(&wt, &[c.name, "--help"], "");
        assert_eq!(h.code, 0, "{}", c.name);
        assert!(h.out.contains("Usage: repotailor"), "{}: {}", c.name, h.out);
    }
}

#[test]
fn f1_exit_codes() {
    let (_d, wt) = repo();
    assert_eq!(cli(&wt, &["status"], "").code, 0);
    assert_eq!(cli(&wt, &["frobnicate"], "").code, 2);
    assert_eq!(cli(&wt, &["status", "--limit", "3"], "").code, 2);
    assert_eq!(cli(&wt, &["log", "--limit", "x"], "").code, 2);
    assert_eq!(cli(&wt, &["show"], "").code, 2);
    // Refused: a folder without a repository; a revision that does not exist; nothing to undo.
    let none = tempfile::tempdir().unwrap();
    assert_eq!(cli(none.path(), &["status"], "").code, 1);
    assert_eq!(cli(&wt, &["show", "no-such-rev"], "").code, 1);
    assert_eq!(cli(&wt, &["undo", "--yes"], "").code, 1);
    // Not available yet or wrong use.
    assert_eq!(cli(&wt, &["ai", "commit-message"], "").code, 2);
}

#[test]
fn human_output_matches_git() {
    let (_d, wt) = repo();
    let status = cli(&wt, &["status"], "");
    assert!(status.out.contains("On branch main"), "{}", status.out);
    assert!(status.out.contains("b.txt"), "{}", status.out);
    let log = cli(&wt, &["log", "--limit", "1"], "");
    assert!(
        log.out.contains("second") && !log.out.contains("first"),
        "{}",
        log.out
    );
}

fn timeline(wt: &std::path::Path) -> Value {
    serde_json::from_str(&cli(wt, &["timeline", "--json"], "").out).unwrap()
}

fn operations(wt: &std::path::Path) -> Vec<Value> {
    timeline(wt)["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "operation")
        .cloned()
        .collect()
}

#[test]
fn f3_writes_ask_first_and_are_operations_with_source_cli() {
    let (_d, wt) = repo();
    let file = wt.join("a.txt");

    // A snapshot of the working files, confirmed by `--yes`.
    let snap = cli(&wt, &["snapshot", "--yes", "--json"], "");
    assert_eq!(snap.code, 0, "{}", snap.err);
    let id = serde_json::from_str::<Value>(&snap.out).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();

    // Then a change the restore must take back.
    std::fs::write(&file, "edited\n").unwrap();
    let point = format!("snapshot:{id}");

    // Without confirmation nothing changes (empty answer, then "n").
    for answer in ["", "n\n"] {
        let r = cli(&wt, &["restore", &point], answer);
        assert_eq!(r.code, 1, "{}", r.err);
        assert!(r.out.contains("Restore:"), "the plan is printed: {}", r.out);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "edited\n");
    }
    assert!(operations(&wt).is_empty());

    // Confirmed on the terminal.
    let r = cli(&wt, &["restore", &point], "y\n");
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "one\ntwo\n");
    let ops = operations(&wt);
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0]["action"], "restore");
    assert_eq!(ops[0]["source"], "cli");
    assert!(ops[0]["snapshot"].is_string(), "a snapshot before it");

    // Undo is an operation too, and brings the edit back; redo repeats the restore.
    let u = cli(&wt, &["undo", "--yes"], "");
    assert_eq!(u.code, 0, "{}", u.err);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "edited\n");
    assert_eq!(operations(&wt)[0]["action"], "undo");
    assert_eq!(operations(&wt)[0]["source"], "cli");
    let r = cli(&wt, &["redo", "--yes"], "");
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "one\ntwo\n");

    // The repository itself is untouched by all this: HEAD and branches are as before.
    assert_eq!(git(&wt, &["log", "--format=%s"]), "second\nfirst\n");
}

#[test]
fn f3_a_bad_restore_point_is_a_usage_error() {
    let (_d, wt) = repo();
    assert_eq!(cli(&wt, &["restore", "nonsense", "--yes"], "").code, 2);
    assert_eq!(cli(&wt, &["restore", "snapshot:nope", "--yes"], "").code, 1);
}

/// F-6: the CLI and MCP crate has no network code of its own, and only `run` and `ai` may reach
/// a host (through `rpt-app`, which uses the Git host's and the AI provider's transports).
#[test]
fn f6_no_network_of_its_own() {
    let manifest =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
    for banned in [
        "reqwest",
        "ureq",
        "hyper",
        "tokio",
        "curl",
        "tk-net",
        "tk-review",
        "tk-ai",
        "russh",
    ] {
        assert!(!manifest.contains(banned), "{banned} in Cargo.toml");
    }
    for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap() {
        let path = entry.unwrap().path();
        let src = std::fs::read_to_string(&path).unwrap();
        // The needles are assembled so this file does not match itself.
        for needle in [
            ["Tcp", "Stream"],
            ["Udp", "Socket"],
            ["to_socket", "_addrs"],
        ] {
            assert!(
                !src.contains(&needle.concat()),
                "{} in {}",
                needle.concat(),
                path.display()
            );
        }
    }
    // Which commands may reach a host: `run` (fetch, pull, push) and `ai`; everything else reads
    // or writes the local repository only.
    let network: Vec<&str> = rpt_cli::COMMANDS
        .iter()
        .filter(|c| c.network)
        .map(|c| c.name)
        .collect();
    assert_eq!(network, ["run", "ai"]);
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Budget `snapshot_write` (wave 2, strand A): times a time machine snapshot
//! (`GitTimeMachine::snapshot`, the path the timer and every action take: open the repository,
//! capture working files, index and refs, write the record commit and its ref) on a repository
//! `scripts/perf/snapshot.mjs` made (2 000 tracked files; 90 of them changed, 10 new).
//!
//! `cargo run --release -p rpt-app --example perf_snapshot -- <repository> [runs] [expected]`
//! prints one JSON line: the median in milliseconds over `runs` runs (default 9, after one
//! warm-up), every run, and the number of changed files. Before each run the changed files get
//! new contents, so every snapshot writes 100 new blobs. With `expected` it fails if a snapshot
//! keeps another number of files, so a fast wrong answer cannot pass.

use std::path::Path;
use std::time::Instant;

use rpt_app::timemachine::{GitTimeMachine, TimeMachineService as _};

/// The files the fixture changed (`c/` modified, `n/` new), found on disk.
fn changed(root: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for dir in ["c", "n"] {
        for e in std::fs::read_dir(root.join(dir)).expect("fixture folder") {
            out.push(e.expect("entry").path());
        }
    }
    out
}

fn touch(files: &[std::path::PathBuf], round: usize) {
    for (i, f) in files.iter().enumerate() {
        let text = format!("round {round} file {i}\n").repeat(40);
        std::fs::write(f, text).expect("write a changed file");
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .expect("usage: perf_snapshot <repository> [runs] [expected]");
    let runs: usize = args.next().map_or(9, |s| s.parse().expect("runs"));
    let expected: Option<usize> = args.next().map(|s| s.parse().expect("expected"));
    let path = Path::new(&path);
    let files = changed(path);
    let tm = GitTimeMachine::default();

    touch(&files, 0);
    let warm = tm.snapshot(path).expect("snapshot");
    if let Some(expected) = expected {
        assert_eq!(
            warm.files.len(),
            expected,
            "the snapshot keeps the wrong number of files"
        );
    }
    let all: Vec<f64> = (1..=runs)
        .map(|round| {
            touch(&files, round);
            let start = Instant::now();
            let s = tm.snapshot(path).expect("snapshot");
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(s.files.len(), warm.files.len());
            ms
        })
        .collect();
    let mut sorted = all.clone();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    println!(
        "{}",
        serde_json::json!({ "median_ms": median, "runs_ms": all, "files": warm.files.len() })
    );
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RequestTailor Authors
// Copyright 2026 The RepoTailor Authors

//! Budget `git_status_large`: times `rpt_app::git::read::working_copy` (RepoTailor's shipped read
//! path: open the repository with RepoTailor's profile, read the working copy) on a repository
//! `scripts/perf/git.mjs` made (50 000 tracked files, 100 changed).
//!
//! `cargo run --release -p rpt-app --example perf_status -- <repository> [runs] [expected]`
//! prints one JSON line: the median in milliseconds over `runs` warm runs (default 9, after one
//! run that warms the file system cache), every run, and the number of changed files. With
//! `expected` it fails if the working copy lists another number of files, so a fast wrong
//! answer cannot pass.

use std::path::Path;
use std::time::Instant;

use rpt_app::git::read;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .expect("usage: perf_status <repository> [runs] [expected]");
    let runs: usize = args.next().map_or(9, |s| s.parse().expect("runs"));
    let expected: Option<usize> = args.next().map(|s| s.parse().expect("expected"));
    let path = Path::new(&path);

    // Warm-up: the first run reads the file system cold.
    let files = read::working_copy(path).expect("working copy").files.len();
    if let Some(expected) = expected {
        assert_eq!(
            files, expected,
            "the working copy lists the wrong number of files"
        );
    }
    let all: Vec<f64> = (0..runs)
        .map(|_| {
            let start = Instant::now();
            let wc = read::working_copy(path).expect("working copy");
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(wc.files.len(), files);
            ms
        })
        .collect();
    let mut sorted = all.clone();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    println!(
        "{}",
        serde_json::json!({ "median_ms": median, "runs_ms": all, "files": files })
    );
}

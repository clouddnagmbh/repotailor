// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Budget `repo_switch`, the native part: what the core reads when the user switches to a
//! repository tab (the summary of the tab, the sidebar lists: worktrees, branches and tags,
//! remotes, stashes; and the changes view: the working copy), through the shipped read path
//! (`rpt_app::workspace` and `rpt_app::git::read`, each call opens the repository), release build.
//!
//! `cargo run --release -p rpt-app --example perf_switch -- <repository-a> <repository-b> [runs]`
//! switches a, b, a, b ... and prints one JSON line: the median in milliseconds over `runs`
//! switches (default 9, after one warm-up switch to each), and every run. The user-interface
//! part is measured by `scripts/perf/switch.mjs`.

use std::path::Path;
use std::time::Instant;

use rpt_app::git::read;
use rpt_app::workspace;

fn switch_to(path: &Path) {
    let id = path.display().to_string();
    workspace::summary(&id, path).expect("summary");
    workspace::worktrees(path).expect("worktrees");
    read::refs(path).expect("refs");
    read::remotes(path).expect("remotes");
    read::stashes(path).expect("stashes");
    read::working_copy(path).expect("working copy");
}

fn main() {
    let mut args = std::env::args().skip(1);
    let usage = "usage: perf_switch <repository-a> <repository-b> [runs]";
    let a = args.next().expect(usage);
    let b = args.next().expect(usage);
    let runs: usize = args.next().map_or(9, |s| s.parse().expect("runs"));
    let (a, b) = (Path::new(&a), Path::new(&b));

    // Warm-up: the first read of each repository hits the file system cold.
    switch_to(a);
    switch_to(b);
    let all: Vec<f64> = (0..runs)
        .map(|i| {
            let target = if i % 2 == 0 { a } else { b };
            let start = Instant::now();
            switch_to(target);
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    let mut sorted = all.clone();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    println!(
        "{}",
        serde_json::json!({ "median_ms": median, "runs_ms": all })
    );
}

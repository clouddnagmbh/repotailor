// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Budget `conflict_forecast`: times `rpt_app::radar::compute` (the conflict radar's shipped path:
//! open the repository with RepoTailor's profile, read the working copy and the targets, merge each
//! target in memory) on a repository `scripts/perf/forecast.mjs` made: a branch with 1000 changed
//! files against an upstream that changes 1000 files too, 100 of them on both sides (50 of those
//! conflict).
//!
//! `cargo run --release -p rpt-app --example perf_forecast -- <repository> [runs] [conflicts] [both]`
//! prints one JSON line: the median in milliseconds over `runs` warm runs (default 9, after one
//! run that warms the file system cache), every run, and what the upstream's forecast found. With
//! `conflicts` and `both` it fails if the upstream's forecast names another number of conflicted
//! files or of files both sides changed, so a fast wrong answer cannot pass.

use std::path::Path;
use std::time::Instant;

use rpt_app::radar::{self, ConflictRadar, ForecastTarget};

fn upstream(r: &ConflictRadar) -> (u32, usize, usize) {
    let f = r
        .forecasts
        .iter()
        .find(|f| f.target == ForecastTarget::Upstream)
        .expect("a forecast against the upstream");
    let incoming = f.files.len();
    (f.conflicts, incoming, r.forecasts.len())
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .expect("usage: perf_forecast <repository> [runs] [conflicts] [both]");
    let runs: usize = args.next().map_or(9, |s| s.parse().expect("runs"));
    let conflicts: Option<u32> = args.next().map(|s| s.parse().expect("conflicts"));
    let both: Option<usize> = args.next().map(|s| s.parse().expect("both"));
    let path = Path::new(&path);

    // Warm-up: the first run reads the file system cold.
    let first = radar::compute(path, None).expect("radar");
    assert!(first.problems.is_empty(), "{:?}", first.problems);
    let (found, files, targets) = upstream(&first);
    if let Some(expected) = conflicts {
        assert_eq!(found, expected, "the forecast names the wrong conflicts");
    }
    if let Some(expected) = both {
        assert_eq!(files, expected, "the forecast lists the wrong files");
    }
    let all: Vec<f64> = (0..runs)
        .map(|_| {
            let start = Instant::now();
            let r = radar::compute(path, None).expect("radar");
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(upstream(&r), (found, files, targets));
            ms
        })
        .collect();
    let mut sorted = all.clone();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    println!(
        "{}",
        serde_json::json!({
            "median_ms": median,
            "runs_ms": all,
            "conflicts": found,
            "files": files,
            "targets": targets,
        })
    );
}

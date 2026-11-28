// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Budget `stats_activity`: the activity statistics (calendar days, weekdays, hours) of a
//! repository with 100 000 commits, through the shipped service (`rpt_app::stats::Stats`), median
//! of `runs`.
//!
//! `cargo run --release -p rpt-app --example perf_stats -- <repository> [runs]` prints one JSON
//! line; `scripts/perf/stats.mjs` makes the repository.

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use rpt_app::stats::{Stats, StatsQuery, StatsService};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("usage: perf_stats <repository> [runs]");
    let runs: usize = args.next().map_or(5, |n| n.parse().expect("runs"));
    let path = Path::new(&path);
    let never = AtomicBool::new(false);
    let query = StatsQuery::default();

    let mut times = Vec::new();
    let mut total = 0;
    let mut days = 0;
    // One warm-up (file system cache), then the measured runs.
    for run in 0..=runs {
        let start = Instant::now();
        let a = Stats.activity(path, &query, &never).expect("activity");
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        total = a.total;
        days = a.days.len();
        if run > 0 {
            times.push(ms);
        }
    }
    let all = times.clone();
    times.sort_by(f64::total_cmp);
    let median = times[times.len() / 2];
    println!(
        "{}",
        serde_json::json!({ "median_ms": median, "runs_ms": all, "total": total, "days": days })
    );
}

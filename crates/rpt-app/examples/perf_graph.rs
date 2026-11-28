// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RequestTailor Authors
// Copyright 2026 The RepoTailor Authors

//! Budget `git_graph_large`, the native part: the first page of the commit graph of a repository
//! with 100 000 commits, through RepoTailor's shipped read path (`rpt_app::git::read::graph`:
//! open the repository, read the 2000 rows of the page), release build, median of `runs`.
//!
//! `cargo run --release -p rpt-app --example perf_graph -- <repository> [runs] [page]` prints one
//! JSON line; `scripts/perf/git.mjs` makes the repository.

use std::path::Path;
use std::time::Instant;

use rpt_app::git::{read, types::graph::GitGraphQuery};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .expect("usage: perf_graph <repository> [runs] [page]");
    let runs: usize = args.next().map_or(5, |n| n.parse().expect("runs"));
    let page: u32 = args.next().map_or(2000, |n| n.parse().expect("page"));
    let path = Path::new(&path);

    let mut times = Vec::new();
    let mut rows = 0;
    let mut more = false;
    // One warm-up (file system cache), then the measured runs.
    for run in 0..=runs {
        let start = Instant::now();
        let graph = read::graph(
            path,
            &GitGraphQuery {
                skip: 0,
                limit: page,
                refs: None,
            },
        )
        .expect("graph");
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        rows = graph.commits.len();
        more = graph.more;
        if run > 0 {
            times.push(ms);
        }
    }
    let all = times.clone();
    times.sort_by(f64::total_cmp);
    let median = times[times.len() / 2];
    println!(
        "{}",
        serde_json::json!({ "median_ms": median, "runs_ms": all, "rows": rows, "more": more })
    );
}

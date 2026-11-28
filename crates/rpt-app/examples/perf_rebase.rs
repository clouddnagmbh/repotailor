// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Budget `rebase_100` (wave 3, strand A): times a rebase of 100 commits without conflicts
//! through the shipped path (`rpt_app::rebase::run`: plan, snapshot before, the kit's replay,
//! backup ref, journal, operation log) on a repository `scripts/perf/rebase.mjs` made (`feat`
//! with 100 commits on an older `main`).
//!
//! `cargo run --release -p rpt-app --example perf_rebase -- <repository> [runs]` prints one JSON
//! line: the median in milliseconds over `runs` runs (default 5, after one warm-up) and every
//! run. After each run the rebase is undone (not timed). It fails unless every run replays 100
//! commits onto `main` and leaves a backup ref with the old tip, so a fast wrong answer cannot
//! pass.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use rpt_app::oplog::GitOperationLog;
use rpt_app::rebase::{self, RebaseRequest};
use rpt_app::sync::Writer;
use tk_git::NoCredentials;

fn tip(path: &Path, name: &str) -> String {
    let repo = gix::open(path).expect("repository");
    let mut r = repo.find_reference(name).expect("ref");
    r.peel_to_id().expect("id").to_string()
}

/// Ids of the commits on `feat` that `main` does not have.
fn ahead(path: &Path) -> usize {
    let repo = gix::open(path).expect("repository");
    let feat = gix::ObjectId::from_hex(tip(path, "refs/heads/feat").as_bytes()).unwrap();
    let main = gix::ObjectId::from_hex(tip(path, "refs/heads/main").as_bytes()).unwrap();
    repo.rev_walk([feat])
        .with_hidden([main])
        .all()
        .expect("walk")
        .count()
}

fn backups_holding(path: &Path, id: &str) -> usize {
    let repo = gix::open(path).expect("repository");
    let id = gix::ObjectId::from_hex(id.as_bytes()).expect("an id");
    let refs = repo.references().expect("refs");
    refs.prefixed("refs/repotailor/backup/")
        .expect("prefixed")
        .filter_map(Result::ok)
        .filter(|r| r.id() == id)
        .count()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("usage: perf_rebase <repository> [runs]");
    let runs: usize = args.next().map_or(5, |s| s.parse().expect("runs"));
    let path = Path::new(&path);
    rpt_app::undo::install_operation_log(Arc::new(GitOperationLog::default()));
    let writer = Writer {
        profiles: None,
        committed: None,
        signer: None,
        credentials: &NoCredentials,
        identity: None,
        unsaved: false,
    };
    let action = RebaseRequest {
        branch: None,
        onto: "main".into(),
        upstream: None,
        steps: Vec::new(),
        autosquash: false,
        allow_published: false,
    }
    .action();
    let old = tip(path, "refs/heads/feat");
    let once = || -> f64 {
        let held = backups_holding(path, &old);
        let start = Instant::now();
        let done = rebase::run(&writer, path, &action).expect("rebase");
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        assert!(done.stopped.is_none(), "the rebase stopped");
        assert_ne!(tip(path, "refs/heads/feat"), old, "feat did not move");
        assert_eq!(ahead(path), 100, "100 commits replayed onto main");
        assert!(
            backups_holding(path, &old) > held,
            "a backup ref holds the old tip"
        );
        writer
            .undo_operation(path, &done.result.operation.id)
            .expect("undo");
        assert_eq!(tip(path, "refs/heads/feat"), old, "the undo puts feat back");
        ms
    };
    once();
    let all: Vec<f64> = (0..runs).map(|_| once()).collect();
    let mut sorted = all.clone();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    println!(
        "{}",
        serde_json::json!({ "median_ms": median, "runs_ms": all, "commits": 100 })
    );
}

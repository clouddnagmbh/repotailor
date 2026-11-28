// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Measurement mode for the budgets `cold_start` and `idle_memory` (scripts/perf/desktop.mjs,
//! perf/README.md). `RPT_PERF_DIR` receives `marks.log`; `RPT_PERF_T0` is the Unix time in ms the
//! measuring script took right before it started the app. Outside measurement mode nothing here
//! does anything.

use std::collections::HashSet;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

fn dir() -> Option<PathBuf> {
    std::env::var_os("RPT_PERF_DIR").map(PathBuf::from)
}

/// Milliseconds since `RPT_PERF_T0`, or `None` if it is not set.
fn elapsed_ms() -> Option<f64> {
    let t0: f64 = std::env::var("RPT_PERF_T0").ok()?.trim().parse().ok()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    Some(now.as_secs_f64() * 1000.0 - t0)
}

/// Appends `<name> <ms>` to `RPT_PERF_DIR/marks.log` the first time it is called with `name`.
pub fn mark_once(name: &str) {
    static SEEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let Some(dir) = dir() else { return };
    let seen = SEEN.get_or_init(Default::default);
    if !seen
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(name.to_owned())
    {
        return;
    }
    let Some(ms) = elapsed_ms() else { return };
    let line = format!("{name} {ms:.1}\n");
    let written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("marks.log"))
        .and_then(|mut f| f.write_all(line.as_bytes()));
    if let Err(e) = written {
        eprintln!("RepoTailor: cannot write a perf mark: {e}");
    }
}

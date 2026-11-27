// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// `snapshot_write` (perf/README.md): a snapshot of a working copy with 100 changed files, release example crates/gt-app/examples/perf_snapshot.rs, median of 9.
// Interface stub of wave 2: strand A builds the measurement, then removes `pending` from
// perf/budgets.toml in the same commit. Until then the part reports nothing.

/**
 * @param {{ root: string }} _ctx
 * @returns {Promise<{ results: Record<string, number>, details: Record<string, unknown> }>}
 */
export async function measureSnapshot(_ctx) {
  return { results: {}, details: { pending: "wave 2, strand A" } };
}

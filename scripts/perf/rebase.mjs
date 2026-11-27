// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// `rebase_100` (perf/README.md): a rebase of 100 commits without conflicts, including the backup
// ref, release example crates/gt-app/examples/perf_rebase.rs (the shipped path,
// `gt_app::rebase`), median of 5.
// Interface stub of wave 3: strand A builds the measurement, then removes `pending` from
// perf/budgets.toml in the same commit. Until then the part reports nothing.

/**
 * @param {{ root: string }} _ctx
 * @returns {Promise<{ results: Record<string, number>, details: Record<string, unknown> }>}
 */
export async function measureRebase(_ctx) {
  return { results: {}, details: { pending: "wave 3, strand A" } };
}

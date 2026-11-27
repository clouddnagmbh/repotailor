// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// `conflict_forecast` (perf/README.md): the in-memory merge forecast of a branch with 1000 changed files against its upstream, release example crates/gt-app/examples/perf_forecast.rs, median of 9.
// Interface stub of wave 2: strand D builds the measurement, then removes `pending` from
// perf/budgets.toml in the same commit. Until then the part reports nothing.

/**
 * @param {{ root: string }} _ctx
 * @returns {Promise<{ results: Record<string, number>, details: Record<string, unknown> }>}
 */
export async function measureForecast(_ctx) {
  return { results: {}, details: { pending: "wave 2, strand D" } };
}

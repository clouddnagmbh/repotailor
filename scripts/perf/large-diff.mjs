// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// `large_diff_frame` (perf/README.md): p95 frame time while scrolling the diff of a 10 MB file in
// the kit's diff view (Playwright, Chrome, mock backend; apps/dev/e2e-perf/large-diff.measure.ts).
// Interface stub of wave 3: strand G builds the measurement, then removes `pending` from
// perf/budgets.toml in the same commit. Until then the part reports nothing.

/**
 * @param {{ root: string }} _ctx
 * @returns {Promise<{ results: Record<string, number>, details: Record<string, unknown> }>}
 */
export async function measureLargeDiff(_ctx) {
  return { results: {}, details: { pending: "wave 3, strand G" } };
}

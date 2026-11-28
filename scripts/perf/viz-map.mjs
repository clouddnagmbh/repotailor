// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// `viz_branch_map` (perf/README.md): the kit's branch map with 500 branches until drawn
// (Playwright, Chrome, harness page apps/dev/viz-map.html; apps/dev/e2e-perf/viz-map.measure.ts).

import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

/**
 * @param {{ root: string }} ctx
 * @returns {Promise<{ results: Record<string, number>, details: Record<string, unknown> }>}
 */
export async function measureVizMap({ root }) {
  const out = mkdtempSync(join(tmpdir(), "rpt-perf-viz-map-"));
  try {
    const args = ["playwright", "test", "-c", "e2e-perf/viz-map.perf.config.ts"];
    console.log(`$ npx ${args.join(" ")}`);
    const run = spawnSync("npx", args, { cwd: join(root, "apps/dev"), stdio: "inherit", env: { ...process.env, RPT_PERF_OUT: out } });
    if (run.status !== 0) throw new Error("the branch map measurement failed");
    const r = JSON.parse(readFileSync(join(out, "viz-map.json"), "utf8"));
    const { viz_branch_map, ...details } = r;
    return { results: { viz_branch_map }, details };
  } finally {
    rmSync(out, { recursive: true, force: true });
  }
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The view part of `git_graph_large` and `git_graph_frame` (perf/README.md), the way RequestTailor
// measures it: a Playwright test in apps/dev (e2e-perf/graph.measure.ts) against the mock backend
// with the kit's synthetic history (`?graph=100000` for the first rows, `?graph=10000` for the
// scroll frames). `git_graph_large` is the native first page (`git_graph_native`, the `graph`
// part) plus the time until the first rows are on screen.

import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const round = (v) => Math.round(v * 10) / 10;

/** `git_graph_large` = native first page + view part (both medians, ms). */
export function combineGraphLarge(nativeMs, viewMs) {
  if (!Number.isFinite(nativeMs)) throw new Error("git_graph_native is missing: run the `graph` part first (node scripts/perf/run.mjs --only graph,graph-view)");
  if (!Number.isFinite(viewMs)) throw new Error("the view part measured no first_rows_ms");
  return round(nativeMs + viewMs);
}

/**
 * @param {{ root: string, nativeMs: number }} ctx `nativeMs`: the median of `git_graph_native`
 * @returns {Promise<{ results: Record<string, number>, details: Record<string, unknown> }>}
 */
export async function measureGraphView({ root, nativeMs }) {
  const out = mkdtempSync(join(tmpdir(), "rpt-perf-graph-view-"));
  try {
    const args = ["playwright", "test", "-c", "e2e-perf/graph.perf.config.ts"];
    console.log(`$ npx ${args.join(" ")}`);
    const run = spawnSync("npx", args, { cwd: join(root, "apps/dev"), stdio: "inherit", env: { ...process.env, RPT_PERF_OUT: out } });
    if (run.status !== 0) throw new Error("the graph view measurement failed");
    const large = JSON.parse(readFileSync(join(out, "graph-large.json"), "utf8"));
    const frame = JSON.parse(readFileSync(join(out, "graph-frame.json"), "utf8"));
    return {
      results: { git_graph_large: combineGraphLarge(nativeMs, large.first_rows_ms), git_graph_frame: frame.git_graph_frame },
      details: {
        commits: large.commits,
        native_ms: nativeMs,
        view_ms: large.first_rows_ms,
        view_runs_ms: large.runs,
        rendered_rows: large.rendered_rows,
        frame: { commits: frame.commits, phases: frame.phases, refresh_ms: frame.refresh_ms, dropped: frame.dropped, rendered_rows: frame.rendered_rows },
      },
    };
  } finally {
    rmSync(out, { recursive: true, force: true });
  }
}

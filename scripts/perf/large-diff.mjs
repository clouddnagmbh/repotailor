// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// `large_diff_frame` (perf/README.md): p95 frame time while scrolling the diff of a 10 MB file in
// the kit's diff view (Playwright, Chrome, mock backend; apps/dev/e2e-perf/large-diff.measure.ts).
// It measures the view, not Git: the mock serves README.md as a 10 MB text with edits
// (`?bigdiff=10`). Needs the kit's virtualised text diff (tailor-kit with `w3/large-diff`).

import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

/**
 * @param {{ root: string }} ctx
 * @returns {Promise<{ results: Record<string, number>, details: Record<string, unknown> }>}
 */
export async function measureLargeDiff({ root }) {
  const out = mkdtempSync(join(tmpdir(), "rpt-perf-large-diff-"));
  try {
    const args = ["playwright", "test", "-c", "e2e-perf/large-diff.perf.config.ts"];
    console.log(`$ npx ${args.join(" ")}`);
    const run = spawnSync("npx", args, { cwd: join(root, "apps/dev"), stdio: "inherit", env: { ...process.env, RPT_PERF_OUT: out } });
    if (run.status !== 0) throw new Error("the large diff measurement failed");
    const r = JSON.parse(readFileSync(join(out, "large-diff.json"), "utf8"));
    const { large_diff_frame, ...details } = r;
    return { results: { large_diff_frame }, details };
  } finally {
    rmSync(out, { recursive: true, force: true });
  }
}

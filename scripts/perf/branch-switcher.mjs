// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// `palette_open` and `branch_switcher` (perf/README.md, wave 8, strand B): the time from the key
// press to the first result of the command palette (500 commands, median of 9) and p95 per key
// press while the branch switcher filters 5 000 refs (Playwright, Chrome, mock backend;
// apps/dev/e2e-perf/palette.measure.ts). It measures the view, not Git.

import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

/**
 * @param {{ root: string }} ctx
 * @returns {Promise<{ results: Record<string, number>, details: Record<string, unknown> }>}
 */
export async function measureBranchSwitcher({ root }) {
  const out = mkdtempSync(join(tmpdir(), "rpt-perf-palette-"));
  try {
    const args = ["playwright", "test", "-c", "e2e-perf/palette.perf.config.ts"];
    console.log(`$ npx ${args.join(" ")}`);
    const run = spawnSync("npx", args, { cwd: join(root, "apps/dev"), stdio: "inherit", env: { ...process.env, RPT_PERF_OUT: out } });
    if (run.status !== 0) throw new Error("the palette measurement failed");
    const r = JSON.parse(readFileSync(join(out, "palette.json"), "utf8"));
    const { palette_open, branch_switcher, ...details } = r;
    return { results: { palette_open, branch_switcher }, details };
  } finally {
    rmSync(out, { recursive: true, force: true });
  }
}

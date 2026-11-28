// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// `sync_popover` (perf/README.md): click until the sync popover is drawn with 1 000 commits on
// each side (capped to 200 each; Playwright, Chrome, mock backend,
// apps/dev/e2e-perf/sync-popover.measure.ts). It measures the view, not Git: the mock serves a
// long diverged state (`?syncbig=1000`); the core's own read is covered by `sync_overview.rs`.

import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

/**
 * @param {{ root: string }} ctx
 * @returns {Promise<{ results: Record<string, number>, details: Record<string, unknown> }>}
 */
export async function measureSyncPopover({ root }) {
  const out = mkdtempSync(join(tmpdir(), "rpt-perf-sync-popover-"));
  try {
    const args = ["playwright", "test", "-c", "e2e-perf/sync-popover.perf.config.ts"];
    console.log(`$ npx ${args.join(" ")}`);
    const run = spawnSync("npx", args, { cwd: join(root, "apps/dev"), stdio: "inherit", env: { ...process.env, RPT_PERF_OUT: out } });
    if (run.status !== 0) throw new Error("the sync popover measurement failed");
    const r = JSON.parse(readFileSync(join(out, "sync-popover.json"), "utf8"));
    const { sync_popover, ...details } = r;
    return { results: { sync_popover }, details };
  } finally {
    rmSync(out, { recursive: true, force: true });
  }
}

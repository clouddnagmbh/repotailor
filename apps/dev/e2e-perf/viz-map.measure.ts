// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// `viz_branch_map` (perf/README.md): the kit's branch map with 500 branches from the call until it
// is on screen (layout, SVG, one painted frame), median of 9 mounts after one warm-up (Chrome,
// harness page apps/dev/viz-map.html). Only measures; the gate is
// `node scripts/check-perf-budgets.mjs` over perf/results.json.

import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

import { expect, test } from "@playwright/test";

const BRANCHES = 500;
const RUNS = 9;
const round = (n: number) => Math.round(n * 10) / 10;

test("viz_branch_map: 500 branches until drawn", async ({ page }) => {
  const throttle = Number(process.env.RPT_PERF_CPU_THROTTLE ?? 1);
  if (throttle > 1) {
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Emulation.setCPUThrottlingRate", { rate: throttle });
  }
  await page.goto("/viz-map.html");
  await page.waitForFunction(() => typeof window.drawBranchMap === "function");
  const runs: number[] = [];
  let lines = 0;
  for (let i = 0; i <= RUNS; i++) {
    const r = await page.evaluate((n) => window.drawBranchMap(n), BRANCHES);
    lines = r.lines;
    if (i > 0) runs.push(r.ms);
  }
  expect(lines).toBeGreaterThanOrEqual(BRANCHES);
  const sorted = [...runs].sort((a, b) => a - b);
  const median = round(sorted[Math.floor(sorted.length / 2)]!);
  const dir = process.env.RPT_PERF_OUT;
  if (dir) {
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, "viz-map.json"), `${JSON.stringify({ viz_branch_map: median, runs: runs.map(round), branches: BRANCHES, lines }, null, 2)}\n`);
  }
  console.log(`viz_branch_map: median ${median} ms (${runs.map(round).join(", ")}), ${lines} lines`);
});

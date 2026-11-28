// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// `sync_popover` (perf/README.md): the time from the click on "Resolve ↓1000 ↑1000…" until the
// popover is drawn with both lists (1 000 commits on each side, capped to 200 each, "+800"),
// median of 9. The click is dispatched in the page and the clock stops at the second animation
// frame after the 400 rows exist, so style, layout and paint of the popover are in the number.
// The mock backend serves the long diverged state (`?syncbig=1000`). Only measures; the gate is
// `node scripts/check-perf-budgets.mjs` over perf/results.json.

import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

import { expect, test } from "@playwright/test";

const RUNS = 9;
const round = (n: number) => Math.round(n * 100) / 100;

test("sync_popover: click until drawn with 1 000 commits per side", async ({ page }) => {
  const throttle = Number(process.env.RPT_PERF_CPU_THROTTLE ?? 1);
  if (throttle > 1) {
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Emulation.setCPUThrottlingRate", { rate: throttle });
  }
  await page.goto("/?open=1&scenario=clean&syncbig=1000");
  const button = page.getByTestId("sync-primary");
  await expect(button).toHaveText(/Resolve ↓1000 ↑1000/);
  const samples: number[] = [];
  for (let run = 0; run < RUNS + 1; run++) {
    const ms = await page.evaluate(async () => {
      const frame = () => new Promise<number>((r) => requestAnimationFrame(r));
      const primary = document.querySelector<HTMLElement>('[data-testid="sync-primary"]')!;
      await frame();
      const t0 = performance.now();
      primary.click();
      while (document.querySelectorAll('[data-testid="sync-popover"] [data-testid="sync-commit"]').length < 400) await frame();
      await frame();
      return performance.now() - t0;
    });
    // The first run warms the page up and is not counted.
    if (run > 0) samples.push(ms);
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("sync-popover")).toHaveCount(0);
  }
  const sorted = [...samples].sort((a, b) => a - b);
  const median = round(sorted[Math.floor(sorted.length / 2)]!);
  const dir = process.env.RPT_PERF_OUT;
  if (dir) {
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, "sync-popover.json"), `${JSON.stringify({ sync_popover: median, samples: samples.map(round), runs: RUNS }, null, 2)}\n`);
  }
  console.log(`sync_popover: median ${median} ms (${samples.map(round).join(", ")})`);
});

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// `large_diff_frame` (perf/README.md): p95 frame interval while scrolling the diff of a file of
// 10 MB in the kit's diff view, in three phases of 240 frames (a wheel step of 900 px per frame,
// a jump to a random place per frame, PageDown per frame). The mock backend serves README.md as
// a 10 MB text with an edit every 8 lines (`?bigdiff=10`). Also checks that the view is
// virtualised (few rows in the DOM) and that the edits are there. Only measures; the gate is
// `node scripts/check-perf-budgets.mjs` over perf/results.json.

import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

import { expect, test } from "@playwright/test";

const MEGABYTES = 10;
const FRAMES = 240;
const round = (n: number) => Math.round(n * 100) / 100;

function percentile(sorted: number[], p: number): number {
  const i = Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1));
  return sorted[i] ?? Number.NaN;
}

test("large_diff_frame: scrolling the diff of 10 MB", async ({ page }) => {
  const throttle = Number(process.env.RPT_PERF_CPU_THROTTLE ?? 1);
  if (throttle > 1) {
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Emulation.setCPUThrottlingRate", { rate: throttle });
  }
  await page.goto(`/?open=1&bigdiff=${MEGABYTES}`);
  await page.getByTestId("git-all-changes").click();
  const opened = Date.now();
  await page.locator('[data-testid="changes-row"][data-path="/README.md"]').click();
  const view = page.getByTestId("text-diff-virtual");
  await expect(view).toBeVisible({ timeout: 120_000 });
  const openMs = Date.now() - opened;
  const rows = Number(await view.getAttribute("data-rows"));
  expect(rows).toBeGreaterThan(100_000);

  const raw = await view.evaluate(async (el, frames) => {
    const frame = () => new Promise<number>((r) => requestAnimationFrame(r));
    const idle: number[] = [];
    let last = await frame();
    for (let i = 0; i < 60; i++) {
      const t = await frame();
      idle.push(t - last);
      last = t;
    }
    let seed = 42;
    const next = () => (seed = (seed * 1103515245 + 12345) % 2 ** 31) / 2 ** 31;
    const steps: Record<string, () => void> = {
      wheel: () => {
        el.scrollTop += 900;
      },
      jump: () => {
        el.scrollTop = Math.floor(next() * el.scrollHeight);
      },
      page: () => {
        el.scrollTop += el.clientHeight;
      },
    };
    const phases: { name: string; intervals: number[] }[] = [];
    for (const [name, step] of Object.entries(steps)) {
      el.scrollTop = 0;
      await frame();
      last = await frame();
      const intervals: number[] = [];
      for (let i = 0; i < frames; i++) {
        step();
        const t = await frame();
        intervals.push(t - last);
        last = t;
      }
      phases.push({ name, intervals });
    }
    const drawn = el.querySelectorAll('[data-testid="text-line"]').length;
    return { idle, phases, drawn };
  }, FRAMES);
  const sort = (a: number[]) => [...a].sort((x, y) => x - y);
  const refreshMs = percentile(sort(raw.idle), 50);
  const phases = raw.phases.map(({ name, intervals }) => {
    const s = sort(intervals);
    return { name, frames: s.length, p50: round(percentile(s, 50)), p95: round(percentile(s, 95)), max: round(s[s.length - 1]!) };
  });
  const all = sort(raw.phases.flatMap((p) => p.intervals));
  const p95 = round(percentile(all, 95));
  expect(raw.drawn).toBeLessThan(200);
  const dir = process.env.RPT_PERF_OUT;
  if (dir) {
    mkdirSync(dir, { recursive: true });
    writeFileSync(
      join(dir, "large-diff.json"),
      `${JSON.stringify({ large_diff_frame: p95, phases, refresh_ms: round(refreshMs), open_ms: openMs, rows, drawn_rows: raw.drawn, megabytes: MEGABYTES }, null, 2)}\n`,
    );
  }
  console.log(`large_diff_frame: p95 ${p95} ms (${phases.map((p) => `${p.name} ${p.p95}`).join(", ")}), ${rows} rows, ${raw.drawn} drawn, opened in ${openMs} ms`);
});

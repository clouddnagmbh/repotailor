// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RequestTailor Authors
// Copyright 2026 The RepoTailor Authors

// The view part of the budgets `git_graph_large` and `git_graph_frame` (perf/README.md), after
// RequestTailor's apps/web/e2e/perf/graph*.measure.ts. The mock backend serves the kit's
// synthetic history (`?graph=<n>`: feature branches, merges, octopus merges, a second root, tags).
// - `git_graph_large` (view part): a repository with 100 000 commits; from the click on the graph
//   tool of the sidebar until the first rows are on screen (the frame after at least ten rows
//   were inserted), ms; median of five openings after one warm-up. Also checks that the list is
//   virtualised (fewer than 120 rows in the DOM).
// - `git_graph_frame`: a repository with 10 000 commits; p95 frame interval while scrolling the
//   whole history in three phases of 240 frames (900 px per frame, a jump to a random place per
//   frame, PageDown per frame). Also checks that scrolling loaded every page.
// Only measures; the gate is `node scripts/check-perf-budgets.mjs` over perf/results.json.

import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

import { expect, test, type Page } from "@playwright/test";

const LARGE = 100_000;
const FRAME_COMMITS = 10_000;
const RUNS = 5;
const FRAMES = 240;
const ROW = 28;

const round = (n: number) => Math.round(n * 100) / 100;

function percentile(sorted: number[], p: number): number {
  const i = Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1));
  return sorted[i] ?? Number.NaN;
}

function writeResult(name: string, value: unknown): void {
  const dir = process.env.RPT_PERF_OUT;
  if (!dir) return;
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, `${name}.json`), `${JSON.stringify(value, null, 2)}\n`);
}

async function openRepository(page: Page, commits: number) {
  // Opt-in, for a slower machine than the development one: RPT_PERF_CPU_THROTTLE=4 slows the page's
  // CPU 4x (CDP `Emulation.setCPUThrottlingRate`). Unset, the measurement is unchanged.
  const throttle = Number(process.env.RPT_PERF_CPU_THROTTLE ?? 1);
  if (throttle > 1) {
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Emulation.setCPUThrottlingRate", { rate: throttle });
  }
  await page.goto(`/?open=1&graph=${commits}`);
  await expect(page.getByTestId("git-tool-graph")).toBeVisible();
}

/** Clicks the graph tool and waits until rows are on screen; ms. */
function openAndTime(page: Page): Promise<number> {
  return page.evaluate(
    () =>
      new Promise<number>((resolve, reject) => {
        const tool = document.querySelector<HTMLElement>('[data-testid="git-tool-graph"]');
        if (!tool) return reject(new Error("graph tool not found"));
        const t0 = performance.now();
        tool.click();
        const check = () => {
          if (document.querySelectorAll('[data-testid="graph-row"]').length >= 10) {
            // The frame after the rows were inserted is the one that shows them.
            requestAnimationFrame(() => resolve(performance.now() - t0));
          } else if (performance.now() - t0 > 60_000) reject(new Error("no rows in 60 s"));
          else requestAnimationFrame(check);
        };
        requestAnimationFrame(check);
      }),
  );
}

test("git_graph_large (view): 100 000 commits", async ({ page }) => {
  await openRepository(page, LARGE);
  const times: number[] = [];
  let rendered = 0;
  for (let i = 0; i <= RUNS; i++) {
    const ms = await openAndTime(page);
    if (i > 0) times.push(ms);
    await expect(page.getByTestId("git-graph")).toBeVisible();
    rendered = await page.locator('[data-testid="graph-row"]').count();
    if (i < RUNS) {
      await page.getByTestId("git-view-close").click();
      await expect(page.getByTestId("git-graph")).toBeHidden();
    }
  }
  const sorted = [...times].sort((a, b) => a - b);
  const median = round(sorted[Math.floor(sorted.length / 2)]!);
  expect(rendered).toBeLessThan(120);
  writeResult("graph-large", { first_rows_ms: median, runs: times.map(round), rendered_rows: rendered, commits: LARGE });
  console.log(`git_graph_large (view): median ${median} ms (${times.map(Math.round).join(", ")}), ${rendered} rows in the DOM`);
});

test("git_graph_frame: scrolling 10 000 commits", async ({ page }) => {
  await openRepository(page, FRAME_COMMITS);
  await openAndTime(page);
  const list = page.getByTestId("graph-list");
  await expect(list).toBeVisible();
  await list.focus();
  const raw = await list.evaluate(
    async (el, { frames, row }) => {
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
      const key = (k: string) => el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));
      const steps: Record<string, () => void> = {
        wheel: () => {
          el.scrollTop += 900;
        },
        jump: () => {
          el.scrollTop = Math.floor(next() * el.scrollHeight);
        },
        keys: () => key("PageDown"),
      };
      const phases: { name: string; intervals: number[] }[] = [];
      for (const [name, step] of Object.entries(steps)) {
        el.scrollTop = 0;
        key("Home");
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
      const rows = el.querySelectorAll('[data-testid="graph-row"]').length;
      return { idle, phases, rows, loaded: Math.round(el.scrollHeight / row) };
    },
    { frames: FRAMES, row: ROW },
  );
  const sort = (a: number[]) => [...a].sort((x, y) => x - y);
  const refreshMs = percentile(sort(raw.idle), 50);
  const phases = raw.phases.map(({ name, intervals }) => {
    const s = sort(intervals);
    return { name, frames: s.length, p50: round(percentile(s, 50)), p95: round(percentile(s, 95)), max: round(s[s.length - 1]!) };
  });
  const all = sort(raw.phases.flatMap((p) => p.intervals));
  const p95 = round(percentile(all, 95));
  expect(raw.rows).toBeLessThan(120);
  expect(raw.loaded).toBe(FRAME_COMMITS);
  writeResult("graph-frame", {
    git_graph_frame: p95,
    phases,
    refresh_ms: round(refreshMs),
    dropped: all.filter((d) => d > refreshMs * 1.5).length,
    rendered_rows: raw.rows,
    commits: FRAME_COMMITS,
  });
  console.log(`git_graph_frame: p95 ${p95} ms (${phases.map((p) => `${p.name} ${p.p95}`).join(", ")}), ${raw.rows} rows in the DOM`);
});

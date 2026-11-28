// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// `palette_open` (key press ⌘K until the first result is drawn, 500 commands, median of 9) and
// `branch_switcher` (time per key press while filtering 5 000 refs, p95), perf/README.md. Both are
// measured in the page: the key press is a real one (Playwright), its `timeStamp` is the start;
// the end is the frame after the palette shows its first result, and for the switcher the task
// after the key press (handlers, Svelte's flush and layout done). Only measures; the gate is
// `node scripts/check-perf-budgets.mjs` over perf/results.json.

import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

import { expect, test } from "@playwright/test";

const mod = process.platform === "darwin" ? "Meta" : "Control";
const round = (n: number) => Math.round(n * 100) / 100;
const percentile = (sorted: number[], p: number) => sorted[Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1))] ?? Number.NaN;

test("palette_open and branch_switcher", async ({ page }) => {
  const throttle = Number(process.env.RPT_PERF_CPU_THROTTLE ?? 1);
  if (throttle > 1) {
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Emulation.setCPUThrottlingRate", { rate: throttle });
  }
  // A marker for every keydown: its timestamp is when the browser delivered the key.
  await page.addInitScript(() => {
    const w = window as unknown as { __keyAt: number };
    const ww = window as unknown as { __keyMs: number | null };
    ww.__keyMs = null;
    const channel = new MessageChannel();
    let started = 0;
    channel.port1.onmessage = () => {
      // The task after the key press: the handlers and Svelte's flush are done; reading a layout
      // property makes style and layout part of the time (painting waits for the frame, which no
      // code of ours can make shorter).
      void document.body.offsetHeight;
      ww.__keyMs = performance.now() - started;
    };
    document.addEventListener(
      "keydown",
      (e) => {
        w.__keyAt = e.timeStamp;
        started = e.timeStamp;
        ww.__keyMs = null;
        channel.port2.postMessage(0);
      },
      true,
    );
  });

  // palette_open: 500 commands from an add-on, plus the ~60 of the extensions.
  await page.goto("/?open=1&branches=clean&commands=500");
  await expect(page.getByTestId("repository-view")).toBeVisible();
  const opens: number[] = [];
  for (let i = 0; i < 12; i++) {
    await page.keyboard.press(`${mod}+k`);
    const ms = await page.evaluate(
      () =>
        new Promise<number>((resolve) => {
          const start = (window as unknown as { __keyAt: number }).__keyAt;
          const done = () => requestAnimationFrame(() => resolve(performance.now() - start));
          if (document.querySelector('[data-testid="palette-option"]')) return done();
          const mo = new MutationObserver(() => {
            if (document.querySelector('[data-testid="palette-option"]')) {
              mo.disconnect();
              done();
            }
          });
          mo.observe(document.body, { childList: true, subtree: true });
        }),
    );
    if (i >= 3) opens.push(ms); // the first presses warm the code up
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("palette")).toHaveCount(0);
  }
  const commandCount = await (async () => {
    await page.keyboard.press(`${mod}+k`);
    const n = Number(await page.getByTestId("palette").getAttribute("data-total"));
    await page.keyboard.press("Escape");
    return n;
  })();
  expect(commandCount).toBeGreaterThan(500);
  const paletteOpen = round([...opens].sort((a, b) => a - b)[Math.floor(opens.length / 2)]!);

  // branch_switcher: 5 000 refs; type words one letter at a time, every letter is a sample.
  await page.goto("/?open=1&branches=clean,5000");
  await expect(page.getByTestId("repository-view")).toBeVisible();
  const samples: number[] = [];
  const words = ["team-12/feature", "feature-4096", "auth", "ada lovelace", "origin/team-3", "zzzz"];
  for (let round_ = 0; round_ < 2; round_++) {
    await page.keyboard.press(`${mod}+b`);
    await expect(page.getByTestId("branch-option").first()).toBeVisible();
    for (const word of words) {
      for (const ch of word) {
        await page.keyboard.press(ch === " " ? "Space" : ch);
        const ms = await page.evaluate(
          () =>
            new Promise<number>((resolve) => {
              const w = window as unknown as { __keyMs: number | null };
              const wait = () => (w.__keyMs === null ? setTimeout(wait, 1) : resolve(w.__keyMs));
              wait();
            }),
        );
        if (round_ === 1) samples.push(ms);
        // A fast typist: about 20 key presses a second.
        await page.waitForTimeout(40);
      }
      await page.getByTestId("branch-input").fill("");
    }
    await page.keyboard.press("Escape");
  }
  const sorted = [...samples].sort((a, b) => a - b);
  const switcherP95 = round(percentile(sorted, 95));
  const dir = process.env.RPT_PERF_OUT;
  if (dir) {
    mkdirSync(dir, { recursive: true });
    writeFileSync(
      join(dir, "palette.json"),
      `${JSON.stringify({ palette_open: paletteOpen, branch_switcher: switcherP95, palette_commands: commandCount, palette_runs: opens.map(round), switcher_samples: samples.length, switcher_p50: round(percentile(sorted, 50)), switcher_max: round(sorted[sorted.length - 1]!) }, null, 2)}\n`,
    );
  }
  console.log(`palette_open: median ${paletteOpen} ms (${commandCount} commands); branch_switcher: p95 ${switcherP95} ms over ${samples.length} key presses`);
});

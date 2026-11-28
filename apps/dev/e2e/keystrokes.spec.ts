// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 1, gate point F-8 and the budget `commit_keystrokes` (perf/budgets.toml, perf/README.md):
// keystrokes from app start to a commit. The last repository reopens (its tab was open), its
// changes are visible without a key, typing the message does not count, and nothing but the
// keyboard is used. A chord (⌘/Ctrl+Enter) is one keystroke. With RPT_PERF_OUT set
// (`node scripts/perf/run.mjs --only keystrokes`) the count is written to
// `<RPT_PERF_OUT>/commit-keystrokes.json`.

import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

import { expect, test, type Page } from "@playwright/test";

const BUDGET = 3;

test("F-8 commit_keystrokes: at most three keys from app start to a commit", async ({ page }) => {
  let keys = 0;
  const press = async (p: Page, key: string) => {
    keys++;
    await p.keyboard.press(key);
  };
  const mod = process.platform === "darwin" ? "Meta" : "Control";

  // App start with the last repository reopened; a name and email are configured.
  await page.goto("/?open=1&identity=1");
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await expect(page.getByTestId("git-message")).not.toBeFocused();

  // ⌘/Ctrl+Enter goes to the message, the message is typed (not counted), ⌘/Ctrl+Enter commits.
  await press(page, `${mod}+Enter`);
  await expect(page.getByTestId("git-message")).toBeFocused();
  await page.keyboard.type("Describe the change");
  await press(page, `${mod}+Enter`);

  await expect(page.getByTestId("git-result")).toBeVisible();
  await expect(page.getByTestId("graph-row").first()).toContainText("Describe the change");
  await expect(page.getByTestId("git-file")).toHaveCount(0);
  expect(keys).toBeLessThanOrEqual(BUDGET);

  const out = process.env.RPT_PERF_OUT;
  if (out) {
    mkdirSync(out, { recursive: true });
    writeFileSync(join(out, "commit-keystrokes.json"), `${JSON.stringify({ commit_keystrokes: keys }, null, 2)}\n`);
  }
});

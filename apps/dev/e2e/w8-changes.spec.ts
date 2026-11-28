// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 8, strand C: the changes view, the commit box and the conflict view on the mock backend,
// with the inputs counted (docs/wellen/welle-8.md, section 12: T-04, T-06, T-08, T-19, T-27,
// T-30; T-05 stays in keystrokes.spec.ts). Light and dark screenshots go to the test output.

import { expect, test, type Page, type TestInfo } from "@playwright/test";

import { TARGETS, trackInputs } from "./support/input-count";
import { fetchIncoming, mergeIncoming } from "./support/sync";

const mod = process.platform === "darwin" ? "Meta" : "Control";
const message = (page: Page) => page.getByTestId("git-message");
const row = (page: Page, path: string) => page.locator(`[data-testid="git-file"][data-path="${path}"]`);

async function shots(page: Page, info: TestInfo, name: string) {
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await page.screenshot({ path: info.outputPath(`${name}-${scheme}.png`) });
  }
}

test("T-04 changes are the start view; a file is one key and its diff shows inline", async ({ page }, info) => {
  const inputs = await trackInputs(page);
  await page.goto("/?open=1&identity=1");
  await expect(page.getByTestId("changes-workspace")).toBeVisible();
  await expect(page.locator('[data-testid="changes-group"]')).toHaveCount(1);
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await expect(page.getByTestId("inline-diff")).toContainText("(edited here)");
  await expect(page.getByTestId("git-view")).toHaveCount(0);
  await inputs.reset();
  await page.keyboard.press("ArrowDown");
  await expect(page.getByTestId("changes-path")).toContainText("blocked.txt");
  await expect(page.getByTestId("inline-diff")).toBeVisible();
  await inputs.expectAtMost(TARGETS["T-04"]!);
  await shots(page, info, "changes");
});

test("T-06 some lines of a file are committed without a mode switch; the rest stays a change", async ({ page }, info) => {
  const inputs = await trackInputs(page);
  await page.goto("/?open=1&identity=1&readme=multi");
  await expect(page.getByTestId("diff-line-check").first()).toBeVisible();
  const boxes = page.getByTestId("diff-line-check");
  const total = await boxes.count();
  expect(total).toBeGreaterThanOrEqual(2);
  await inputs.reset();
  await boxes.last().uncheck();
  await expect(row(page, "/README.md")).toHaveAttribute("data-tick", "some");
  await expect(page.getByTestId("git-file-partial")).toBeVisible();
  await expect(page.getByTestId("git-commit")).toContainText("Commit 3 files");
  await shots(page, info, "partial");
  await page.keyboard.press(`${mod}+Enter`); // outside the message: goes to the message
  await page.keyboard.type("Describe the first lines");
  await page.keyboard.press(`${mod}+Enter`);
  await expect(page.getByTestId("git-result")).toBeVisible();
  const done = await inputs.read();
  expect(done.keys).toBeLessThanOrEqual(2);
  expect(done.clicks).toBe(1); // one box
  // The line that was left out is still a change of the file.
  await expect(row(page, "/README.md")).toBeVisible();
  await expect(page.getByTestId("git-file")).toHaveCount(1);
  await page.getByTestId("place-history").click();
  await expect(page.getByTestId("graph-row").first()).toContainText("Describe the first lines");
});

test("T-08 amend is a box in the commit box: the message loads, one key amends", async ({ page }) => {
  const inputs = await trackInputs(page);
  await page.goto("/?open=1&identity=1");
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await inputs.reset();
  await page.getByTestId("git-amend").check();
  await expect(message(page)).not.toHaveValue("");
  await expect(page.getByTestId("git-commit")).toContainText("Amend");
  await page.keyboard.press(`${mod}+Enter`);
  await expect(page.getByTestId("git-result")).toContainText("Amended");
  await inputs.expectAtMost(TARGETS["T-08"]!);
  await expect(page.getByTestId("git-file")).toHaveCount(0);
});

test("T-27 parking is one click in the list header; Undo is in the status bar", async ({ page }) => {
  const inputs = await trackInputs(page);
  await page.goto("/?open=1&identity=1");
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await inputs.reset();
  await page.getByTestId("changes-park").click();
  await expect(page.getByTestId("git-file")).toHaveCount(0);
  await inputs.expectAtMost(TARGETS["T-27"]!);
  await expect(page.getByTestId("undo-hint")).toBeVisible();
  await page.getByTestId("undo-hint-undo").click();
  await expect(page.getByTestId("git-file")).toHaveCount(3);
});

test("T-30 discarding one file is one click on its hover button; a copy is kept and Undo brings it back", async ({ page }) => {
  const inputs = await trackInputs(page);
  await page.goto("/?open=1&identity=1");
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await inputs.reset();
  const r = row(page, "/README.md");
  await r.hover();
  await r.getByTestId("changes-discard").click();
  await expect(row(page, "/README.md")).toHaveCount(0);
  await expect(page.getByTestId("git-file")).toHaveCount(2);
  await inputs.expectAtMost(TARGETS["T-30"]!);
  await expect(page.getByTestId("git-result")).toContainText("A copy is kept");
  await page.getByTestId("undo-hint-undo").click();
  await expect(row(page, "/README.md")).toBeVisible();
});

test("T-19 a pull that conflicts opens the conflict view by itself; Theirs and one key finish the merge", async ({ page }, info) => {
  const inputs = await trackInputs(page);
  await page.goto("/?open=1&identity=1&scenario=clean&incoming=conflict");
  await expect(page.getByTestId("sync-cluster")).toBeVisible();
  // The mock learns of the incoming commit with a fetch (the app does it in the background).
  await fetchIncoming(page);
  await inputs.reset();
  await mergeIncoming(page);
  await expect(page.getByTestId("merge-files")).toBeVisible();
  await expect(page.getByTestId("text-merge-block")).toHaveCount(1);
  await shots(page, info, "conflict");
  await page.getByTestId("text-merge-theirs").click();
  await page.keyboard.press(`${mod}+Enter`);
  await expect(page.getByTestId("merge-files")).toHaveCount(0);
  // The mock's incoming commit makes the branch diverged: the picture (Resolve…) and the way (Merge)
  // are T-16's two inputs, then Theirs: three clicks and the key. A branch that is only behind pulls in one.
  await inputs.expectAtMost({ actions: TARGETS["T-19"]!.actions! + 1 });
  await expect(page.getByTestId("graph-row").first()).toContainText("Merge");
});

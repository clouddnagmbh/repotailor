// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand C: the history as the main view while the working tree is clean: a range of
// commits, "Squash n commits" with Before and After, cherry-pick, the drag label and consistent
// names, with the inputs counted (T-21, T-22, T-31).

import { expect, test, type Page, type TestInfo } from "@playwright/test";

import { TARGETS, trackInputs } from "./support/input-count";

const mod = process.platform === "darwin" ? "Meta" : "Control";
const rows = (page: Page) => page.getByTestId("history-main").getByTestId("graph-row");

/** The showcase repository has changes; parking them leaves a clean tree with a long history. */
async function cleanHistory(page: Page) {
  await page.goto("/?open=1&identity=1");
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await page.getByTestId("changes-park").click();
  await expect(page.getByTestId("history-main")).toBeVisible();
  await expect(rows(page).first()).toBeVisible();
}

async function shots(page: Page, info: TestInfo, name: string) {
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await page.screenshot({ path: info.outputPath(`${name}-${scheme}.png`) });
  }
}

test("a clean working tree starts in the history, with the graph in the middle", async ({ page }, info) => {
  await cleanHistory(page);
  await expect(page.getByTestId("changes-workspace")).toHaveCount(0);
  expect(await rows(page).count()).toBeGreaterThan(3);
  await shots(page, info, "history");
});

test("the commit details show one Blame for a file, not the kit's and the core's", async ({ page }) => {
  await cleanHistory(page);
  await rows(page).first().click();
  const details = page.getByTestId("git-graph");
  await expect(details.getByRole("button", { name: "File history" })).toBeVisible();
  await expect(details.getByRole("button", { name: /^Blame$/ })).toHaveCount(1);
});

test("T-21 squash the tip: select a range, Squash n commits, Before and After, one key", async ({ page }, info) => {
  const inputs = await trackInputs(page);
  await cleanHistory(page);
  const before = await rows(page).count();
  await inputs.reset();
  // Row 0 is the parked changes; the two commits below it are the tip of main (a merge follows).
  await rows(page).nth(1).click();
  await rows(page).nth(2).click({ modifiers: ["Shift"] });
  await rows(page).nth(2).click({ button: "right" });
  await page.getByRole("menuitem", { name: "Squash 2 commits…" }).click();
  await expect(page.getByTestId("squash-dialog")).toBeVisible();
  await expect(page.getByTestId("before-commit")).toHaveCount(2);
  await expect(page.getByTestId("after-commit").first()).toBeVisible();
  await shots(page, info, "squash");
  await page.keyboard.press(`${mod}+Enter`);
  await expect(page.getByTestId("squash-dialog")).toHaveCount(0);
  const used = await inputs.read();
  expect(used.actions).toBeLessThanOrEqual(5);
  // The parked changes still point at the old tip, so the row count is no measure; main moved.
  await expect(page.getByTestId("undo-hint")).toBeVisible();
  const tip = rows(page).filter({ hasText: "↑" }).first();
  await expect(tip).toContainText("Extend the library");
  await expect(tip).toContainText("↑1");
  expect(before).toBeGreaterThan(0);
  await page.getByTestId("undo-hint-undo").click();
  await expect(rows(page).filter({ hasText: "↑" }).first()).toContainText("Say what the old notes are");
});

test("T-22 cherry-pick is two inputs, named cherry-pick", async ({ page }) => {
  const inputs = await trackInputs(page);
  await cleanHistory(page);
  await inputs.reset();
  await rows(page).nth(3).click({ button: "right" });
  await expect(page.getByRole("menuitem", { name: /^Cherry-pick (to|here)/ })).toBeVisible();
  await expect(page.getByRole("menuitem", { name: /^Revert this commit/ })).toBeVisible();
  await page.getByRole("menuitem", { name: /^Cherry-pick (to|here)/ }).click();
  await inputs.expectAtMost(TARGETS["T-22"]!);
  await expect(page.getByTestId("git-wizard")).toBeVisible();
});

test("T-31 tagging a commit: right click, Tag…, a name and Enter", async ({ page }) => {
  const inputs = await trackInputs(page);
  await cleanHistory(page);
  await inputs.reset();
  await rows(page).nth(2).click({ button: "right" });
  await page.getByRole("menuitem", { name: "Tag…" }).click();
  await page.getByTestId("git-wizard").getByRole("textbox").first().fill("v9.9");
  await page.keyboard.press("Enter");
  await inputs.expectAtMost(TARGETS["T-31"]!);
});

test("a drag shows what the drop would do next to the row", async ({ page }) => {
  await cleanHistory(page);
  const a = await rows(page).nth(1).boundingBox();
  const b = await rows(page).nth(3).boundingBox();
  if (!a || !b) throw new Error("rows are not on screen");
  await page.mouse.move(a.x + 120, a.y + a.height / 2);
  await page.mouse.down();
  await page.mouse.move(b.x + 120, b.y + b.height / 2, { steps: 8 });
  await expect(page.getByTestId("graph-drop-label").first()).toBeVisible();
  await page.mouse.up();
  await page.keyboard.press("Escape");
});

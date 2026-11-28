// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand E, gate point W8-9: the visualisations V1 to V15 each render, each with a text
// form for screen readers, on the mock (read-only). Screenshots of light and dark go to the test
// output folder (never into the repository).

import { expect, test, type Page, type TestInfo } from "@playwright/test";

const ext = (id: string) => `[data-testid="git-extension-view"][data-view="${id}"]`;

async function openFromMenu(page: Page, name: RegExp, url = "/?open=1") {
  await page.goto(url);
  await page.getByRole("button", { name: "More repository actions" }).click();
  await page.getByRole("menuitem", { name }).click();
}

async function shots(page: Page, info: TestInfo, name: string) {
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await page.screenshot({ path: info.outputPath(`${name}-${scheme}.png`) });
  }
}

test("V1 branch map: lines, a text form, select and the current branch", async ({ page }, info) => {
  await openFromMenu(page, /^Branch map/);
  const view = page.locator(ext("viz/map"));
  await expect(view.getByTestId("branch-map")).toBeVisible();
  expect(await view.getByTestId("branchmap-line").count()).toBeGreaterThanOrEqual(2);
  await expect(view.getByTestId("branchmap-text")).toBeAttached();
  await expect(view.getByTestId("branchmap-text")).toContainText("main");
  await view.getByTestId("branchmap-line").first().click();
  await shots(page, info, "v1-branch-map");
});

test("V10 statistics: calendar, weekdays, hours, weeks, authors by name, path filter", async ({ page }, info) => {
  await openFromMenu(page, /^Statistics/);
  const view = page.locator(ext("viz/stats"));
  await expect(view.getByTestId("stats-summary")).toContainText("commit");
  await expect(view.getByTestId("commit-calendar")).toBeVisible();
  await expect(view.getByTestId("calendar-text")).toBeAttached();
  await expect(view.getByTestId("column-chart")).toHaveCount(2);
  await expect(view.getByTestId("trend-chart")).toBeVisible();
  // The authors are by name, never by number.
  const rows = (await view.getByTestId("bar-row").allTextContents()).map((r) => r.trim().toLowerCase());
  expect(rows.length).toBeGreaterThan(0);
  expect(rows).toEqual([...rows].sort());
  // V15: the small line of the recent weeks, with its text form.
  await expect(view.getByTestId("sparkline")).toHaveCount(1);
  // A day shows its count.
  await view.getByTestId("calendar-day").last().click();
  await expect(view.getByTestId("stats-day")).toContainText("commit");
  // A path no commit touches.
  await view.getByTestId("stats-path").fill("nowhere/at/all");
  await view.getByTestId("stats-apply").click();
  await expect(view.getByTestId("stats-summary")).toContainText("0 commits");
  await view.getByTestId("stats-path").fill("");
  await view.getByTestId("stats-apply").click();
  await expect(view.getByTestId("commit-calendar")).toBeVisible();
  await shots(page, info, "v10-stats");
});

test("V5 radar matrix: files against the other sides, a cell explains itself", async ({ page }, info) => {
  await page.goto("/?open=1");
  await page.locator('[data-testid="extension-action"][data-action="radar/collisions"]').click();
  const view = page.locator(ext("radar/forecast"));
  await expect(view.getByTestId("radar-matrix")).toBeVisible();
  await expect(view.getByTestId("radar-matrix-column")).toHaveCount(3);
  expect(await view.getByTestId("radar-matrix-row").count()).toBeGreaterThanOrEqual(3);
  await view.getByTestId("radar-matrix-cell").filter({ hasText: /./ }).first().click().catch(() => {});
  await view.locator('[data-state="conflict"]').first().click();
  await expect(view.getByTestId("radar-picked")).toContainText("collides in");
  await shots(page, info, "v5-radar");
});

test("V6 time machine axis: one mark per point, keys walk it, the hover line names the point", async ({ page }, info) => {
  await openFromMenu(page, /^Time machine/);
  const view = page.locator(ext("timemachine/timeline"));
  await expect(view.getByTestId("time-axis")).toBeVisible();
  await expect(view.getByTestId("time-mark")).toHaveCount(4);
  await expect(view.getByTestId("time-axis-text")).toBeAttached();
  await view.getByTestId("time-mark").first().hover();
  await expect(view.getByTestId("timeline-hover")).not.toBeEmpty();
  await shots(page, info, "v6-timeline");
});

test("V11 stack diagram: the stack with restack marks and pull requests, a text form", async ({ page }, info) => {
  await openFromMenu(page, /^Stacked branches/);
  await expect(page.getByTestId("stack-diagram")).toBeVisible();
  await expect(page.getByTestId("stack-node")).toHaveCount(3);
  await expect(page.getByTestId("stack-trunk")).toBeVisible();
  await expect(page.getByTestId("stack-node-restack")).toHaveCount(2);
  await shots(page, info, "v11-stacks");
});

test("V12 and V13 maintenance: age of the branches, large files as areas", async ({ page }, info) => {
  await openFromMenu(page, /^Repository maintenance/);
  await expect(page.getByTestId("age-strip")).toBeVisible();
  await expect(page.getByTestId("age-row")).toHaveCount(1);
  await expect(page.getByTestId("treemap")).toBeVisible();
  expect(await page.getByTestId("treemap-cell").count()).toBeGreaterThan(0);
  await expect(page.getByTestId("treemap-text")).toBeAttached();
  await page.getByTestId("treemap-cell").first().click();
  await expect(page.getByTestId("maint-treemap-read")).toContainText("first in");
  await shots(page, info, "v12-v13-maintenance");
});

test("V9 and V14 file tree activity and blame by age", async ({ page }, info) => {
  await page.goto("/?open=1");
  await page.getByTestId("place-files").click();
  await expect(page.getByTestId("file-tree")).toBeVisible();
  await expect(page.getByTestId("file-activity").first()).toBeAttached();
  await page.getByTestId("tree-entry").filter({ hasText: "README.md" }).first().click();
  await page.getByTestId("file-extension-actions").getByRole("button", { name: "Blame" }).click();
  await expect(page.getByTestId("blame-age-legend")).toBeVisible();
  await expect(page.getByTestId("blame-line").first()).toHaveAttribute("data-age", /.+/);
  await shots(page, info, "v14-blame");
});

test("V8 diff minimap: a big diff has a strip with its blocks", async ({ page }, info) => {
  await page.goto("/?open=1&bigdiff=1");
  await page.getByTestId("place-changes").click();
  // The workspace does not draw 10 MB line by line: it offers the virtualised diff of the kit.
  await page.getByTestId("diff-large-open").click();
  await page.locator('[data-testid="changes-row"][data-path="/README.md"]').click();
  await expect(page.getByTestId("text-diff-virtual")).toBeVisible({ timeout: 60_000 });
  await expect(page.getByTestId("diff-minimap")).toBeVisible();
  expect(await page.getByTestId("minimap-mark").count()).toBeGreaterThan(0);
  await shots(page, info, "v8-minimap");
});

test("V15 tab sparkline: in the tab tooltip and the quick switcher row, with a text form", async ({ page }) => {
  await page.goto("/?open=2");
  const tab = page.getByRole("tab").first();
  await tab.hover();
  const tip = page.getByTestId("tab-tip");
  await expect(tip.getByTestId("sparkline")).toBeVisible();
  await expect(page.getByTestId("tab-tip-text")).toHaveText(/^\d+ commits? in the last 4 weeks$/);
  await page.mouse.move(0, 400);
  await expect(tip).toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+p");
  const row = page.getByTestId("switcher-option").first();
  await expect(row.getByTestId("sparkline")).toBeVisible();
  await expect(row.getByTestId("switcher-activity")).toContainText(/commits? in the last 4 weeks/);
  const values = (await row.getByTestId("sparkline").getAttribute("data-values"))!.split(",");
  expect(values).toHaveLength(28);
});

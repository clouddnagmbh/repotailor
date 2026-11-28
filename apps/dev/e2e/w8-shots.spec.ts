// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, gate point W8-10: screenshots of the main views of the new window, light and dark, for
// the appendix of docs/wellen/welle-8.md. Runs only when RPT_SHOTS_DIR names the folder to write
// to (the gate run skips it):
//   RPT_SHOTS_DIR=$PWD/docs/wellen/welle-8/nachher npm run e2e -w apps/dev -- w8-shots.spec.ts

import { expect, test, type Page } from "@playwright/test";

import { pullByKey } from "./support/sync";

const dir = process.env.RPT_SHOTS_DIR;

test.skip(!dir, "set RPT_SHOTS_DIR to write the screenshots of the appendix");
test.use({ viewport: { width: 1600, height: 1000 } });

async function shoot(page: Page, name: string) {
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
    await page.waitForTimeout(150);
    await page.screenshot({ path: `${dir}/${name}-${scheme}.png` });
  }
}

async function fromMenu(page: Page, name: RegExp) {
  await page.getByRole("button", { name: "More repository actions" }).click();
  await page.getByRole("menuitem", { name }).click();
}

test("01 first start", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByTestId("first-run-setup")).toBeVisible();
  await shoot(page, "01-first-start");
});

test("02 changes (dirty working tree)", async ({ page }) => {
  await page.goto("/?open=2&identity=1");
  await expect(page.getByTestId("changes-workspace")).toBeVisible();
  await shoot(page, "02-changes");
});

test("03 history (clean working tree)", async ({ page }) => {
  await page.goto("/?open=2&identity=1&scenario=clean");
  await expect(page.getByTestId("graph-row").first()).toBeVisible();
  await shoot(page, "03-history");
});

test("04 branch switcher", async ({ page }) => {
  await page.goto("/?open=1&identity=1&branches=clean,remote,parked");
  await page.keyboard.press("ControlOrMeta+b");
  await expect(page.getByTestId("branch-input")).toBeVisible();
  await shoot(page, "04-branch-switcher");
});

test("05 command palette", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await page.keyboard.press("ControlOrMeta+k");
  await expect(page.getByTestId("palette")).toBeVisible();
  await shoot(page, "05-palette");
});

test("06 sync, diverged", async ({ page }) => {
  await page.goto("/?open=1&identity=1&scenario=diverged");
  await page.getByTestId("sync-primary").click();
  await expect(page.getByTestId("sync-run-merge")).toBeVisible();
  await shoot(page, "06-sync-diverged");
});

test("07 compare", async ({ page }) => {
  await page.goto("/?open=1&identity=1&scenario=diverged");
  await page.getByTestId("sync-primary").click();
  await page.getByTestId("sync-run-compare").click();
  await expect(page.getByTestId("compare-view")).toBeVisible();
  await shoot(page, "07-compare");
});

test("08 conflict", async ({ page }) => {
  await page.goto("/?open=1&identity=1&scenario=clean&incoming=conflict");
  await page.getByTestId("sync-fetch").click();
  await expect(page.getByTestId("sync-cluster")).toHaveAttribute("data-state", "diverged");
  await pullByKey(page);
  await expect(page.getByTestId("text-merge-block")).toHaveCount(1);
  await shoot(page, "08-conflict");
});

test("09 statistics", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await fromMenu(page, /^Statistics/);
  await expect(page.getByTestId("commit-calendar")).toBeVisible();
  await shoot(page, "09-statistics");
});

test("10 branch map", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await fromMenu(page, /^Branch map/);
  await expect(page.getByTestId("branch-map-view")).toBeVisible();
  await shoot(page, "10-branch-map");
});

test("11 repository actions", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await page.getByRole("button", { name: "More repository actions" }).click();
  await expect(page.getByRole("menuitem").first()).toBeVisible();
  await shoot(page, "11-repository-actions");
});

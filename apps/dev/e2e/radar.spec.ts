// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 2, gate point D-5: the conflict radar on the mock (its demo: `feature/login` collides with
// `main` in two files, one of them with a local change in the way, merges cleanly with pull
// request #12, is up to date with its upstream). The Git panel says so, the view lists the files
// with their lines, and "Try the merge…" jumps into the dry
// run of that merge (strand C's view `dryrun/preview`).

import { expect, test } from "@playwright/test";

test("D-5 radar hint in the panel, file list, jump to the merge dry run", async ({ page }) => {
  await page.goto("/?open=1");
  // The hint in the panel.
  const hint = page.locator('[data-testid="extension-action"][data-action="radar/collisions"]');
  await expect(hint).toBeVisible();
  await expect(hint).toHaveText("2 files collide with main");

  // The file list.
  await hint.click();
  const view = page.locator('[data-testid="git-extension-view"][data-view="radar/forecast"]');
  await expect(view).toBeVisible();
  const forecasts = view.getByTestId("radar-forecast");
  await expect(forecasts).toHaveCount(3);
  const main = forecasts.and(page.locator('[data-target="default-branch"]'));
  await expect(main).toHaveAttribute("data-conflicts", "2");
  await expect(main.getByTestId("radar-summary")).toHaveText("2 files collide with main.");
  const files = main.getByTestId("radar-file");
  await expect(files).toHaveCount(3);
  await expect(files.and(page.locator('[data-path="/src/login.ts"]'))).toContainText("collides: lines 12-20, lines 41-47");
  await expect(files.and(page.locator('[data-path="/package.json"]'))).toContainText("merges cleanly");
  await expect(main.getByTestId("radar-uncommitted")).toContainText("README.md");
  const pr = forecasts.and(page.locator('[data-target="pull-request"]'));
  await expect(pr).toContainText("#12 Rework the session store");
  await expect(pr.getByTestId("radar-summary")).toHaveText("Merges cleanly with pull request #12.");
  const up = forecasts.and(page.locator('[data-target="upstream"]'));
  await expect(up.getByTestId("radar-summary")).toHaveText("Up to date with origin/feature/login.");
  await expect(up.getByTestId("radar-try-merge")).toHaveCount(0);
  // Looking again keeps the answer.
  await view.getByTestId("radar-refresh").click();
  await expect(main).toHaveAttribute("data-conflicts", "2");

  // The jump into the merge's dry run.
  await main.getByTestId("radar-try-merge").click();
  await expect(page.locator('[data-testid="git-extension-view"][data-view="dryrun/preview"], [data-testid="git-view-missing"]')).toBeVisible();
});

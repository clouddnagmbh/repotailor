// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 8, click target T-03 (table 12): switching to another open repository. The quick switcher
// takes two counted actions (⌘/Ctrl+P, Enter; typing the name does not count), the tab one click.

import { expect, test } from "@playwright/test";

import { TARGETS, trackInputs } from "./support/input-count";

test("T-03 the quick switcher changes the repository in two actions", async ({ page }) => {
  const inputs = await trackInputs(page);
  await page.goto("/?open=2&identity=1");
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("requesttailor");
  await inputs.reset();
  await page.keyboard.press("ControlOrMeta+p");
  await page.getByTestId("switcher-input").fill("gittailor");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("gittailor");
  await inputs.expectAtMost(TARGETS["T-03"]!);
});

test("T-03 a click on the tab changes the repository in one action", async ({ page }) => {
  const inputs = await trackInputs(page);
  await page.goto("/?open=2&identity=1");
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("requesttailor");
  await inputs.reset();
  await page.getByRole("tab", { name: /^gittailor/ }).click();
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("gittailor");
  await inputs.expectAtMost({ actions: 1 });
});

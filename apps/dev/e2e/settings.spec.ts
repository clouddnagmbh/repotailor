// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 1, strand C, gate point C-6: the settings view shows the pages of `pages.ts`; without
// pages it says so and is not broken. Strands A, D and E add their pages to the same list.

import { expect, test } from "@playwright/test";

const mod = process.platform === "darwin" ? "Meta" : "Control";

test("the menu entry opens the settings with the synchronisation page; Done goes back", async ({ page }) => {
  await page.goto("/?open=1");
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByTestId("settings")).toBeVisible();
  await expect(page.getByRole("navigation", { name: "Settings pages" }).getByRole("button").first()).toHaveText("Synchronisation");
  await expect(page.getByTestId("settings-page-sync")).toBeVisible();
  expect(new URL(page.url()).hash).toBe("#settings/sync");
  await page.getByRole("button", { name: "Done" }).click();
  await expect(page.getByTestId("settings")).toHaveCount(0);
  await expect(page.getByTestId("repository-view")).toBeVisible();
  expect(new URL(page.url()).hash).toBe("");
});

test("the keyboard opens it, and the hash leads straight to it", async ({ page }) => {
  await page.goto("/?open=1");
  await page.keyboard.press(`${mod}+,`);
  await expect(page.getByTestId("settings")).toBeVisible();
  await page.goto("/?open=1#settings/sync");
  await expect(page.getByTestId("settings-page-sync")).toBeVisible();
});

test("background fetch can be switched off and its interval changed", async ({ page }) => {
  await page.goto("/?open=1");
  await page.getByRole("button", { name: "Settings" }).click();
  const on = page.getByRole("checkbox", { name: "Fetch in the background" });
  await expect(on).toBeChecked();
  const minutes = page.getByLabel("Every (minutes)");
  await expect(minutes).toHaveValue("5");
  await minutes.fill("10");
  await minutes.blur();
  await expect(page.getByRole("status")).toHaveText("Saved");
  await on.uncheck();
  await expect(minutes).toBeDisabled();
  await expect(page.getByRole("status")).toHaveText("Saved");
});

test("without any page the view is empty, not broken", async ({ page }) => {
  await page.goto("/?open=1&settingsPages=none");
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByTestId("settings-empty")).toHaveText("There is nothing to set up yet.");
  await page.getByRole("button", { name: "Done" }).click();
  await expect(page.getByTestId("repository-view")).toBeVisible();
});

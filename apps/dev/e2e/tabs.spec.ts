// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 0, strand G2: the shell on the mock backend. Repository tabs: open, switch, close,
// reorder, keyboard, errors.

import { expect, test, type Page } from "@playwright/test";

const tabs = (page: Page) => page.getByRole("tablist", { name: "Repositories" }).getByRole("tab");
const mod = process.platform === "darwin" ? "Meta" : "Control";

test("first start shows the empty state; opening a repository shows it as the active tab", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByTestId("empty-state")).toBeVisible();
  await page.getByRole("button", { name: "Open repository" }).first().click();
  await expect(tabs(page)).toHaveCount(1);
  await expect(tabs(page).first()).toHaveAttribute("aria-selected", "true");
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("gittailor");
  await expect(page.getByRole("navigation", { name: "Repository" })).toContainText("~/src/gittailor");
});

test("tabs switch by click, by number and by Ctrl+Tab", async ({ page }) => {
  await page.goto("/?open=3");
  await expect(tabs(page)).toHaveCount(3);
  await expect(tabs(page).nth(2)).toHaveAttribute("aria-selected", "true");
  await tabs(page).nth(0).click();
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("gittailor");
  await page.keyboard.press(`${mod}+2`);
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("requesttailor");
  await page.keyboard.press("Control+Tab");
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("requesttailor-review");
  await page.keyboard.press("Control+Shift+Tab");
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("requesttailor");
});

test("closing the active tab activates its right neighbour; closing the last shows the empty state", async ({ page }) => {
  await page.goto("/?open=3");
  await tabs(page).nth(1).click();
  await page.getByRole("button", { name: "Close requesttailor", exact: true }).click();
  await expect(tabs(page)).toHaveCount(2);
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("requesttailor-review");
  await page.getByRole("button", { name: "Close requesttailor-review" }).click();
  await page.getByRole("button", { name: "Close gittailor" }).click();
  await expect(page.getByTestId("empty-state")).toBeVisible();
});

test("the keyboard opens a repository; a cancelled picker changes nothing", async ({ page }) => {
  await page.goto("/?picks=/Users/dev/src/requesttailor,-");
  await expect(page.getByTestId("empty-state")).toBeVisible();
  await page.keyboard.press(`${mod}+o`);
  await expect(tabs(page)).toHaveText(["requesttailor"]);
  await page.keyboard.press(`${mod}+o`);
  await expect(tabs(page)).toHaveText(["requesttailor"]);
});

test("a folder outside Git is refused with a message, and the next success clears it", async ({ page }) => {
  await page.goto("/?picks=/tmp/plain,/Users/dev/src/gittailor");
  await page.keyboard.press(`${mod}+o`);
  await expect(page.getByRole("alert")).toContainText("not inside a Git working tree");
  await expect(tabs(page)).toHaveCount(0);
  await page.keyboard.press(`${mod}+o`);
  await expect(page.getByRole("alert")).toHaveCount(0);
  await expect(tabs(page)).toHaveText(["gittailor"]);
});

test("dragging a tab reorders it", async ({ page }) => {
  await page.goto("/?open=3");
  await tabs(page).nth(2).dragTo(tabs(page).nth(0));
  await expect(tabs(page)).toHaveText([/requesttailor-review/, "gittailor", "requesttailor"]);
  await expect(tabs(page).nth(0)).toHaveAttribute("aria-selected", "true");
});

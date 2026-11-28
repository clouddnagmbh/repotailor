// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 1, strand C, gate point C-3: the quick switcher (Cmd/Ctrl+P) lists open and recently
// opened repositories, the input filters, Enter switches or opens.

import { expect, test, type Page } from "@playwright/test";

const mod = process.platform === "darwin" ? "Meta" : "Control";
const options = (page: Page) => page.getByTestId("switcher-option");
const view = (page: Page) => page.getByTestId("repository-view");

test("lists open and recent repositories; typing filters; Enter switches", async ({ page }) => {
  await page.goto("/?open=2");
  await expect(view(page)).toHaveAccessibleName("requesttailor");
  await page.keyboard.press(`${mod}+p`);
  await expect(page.getByRole("dialog", { name: "Switch repository" })).toBeVisible();
  await expect(page.getByRole("combobox", { name: "Repository" })).toBeFocused();
  // Open ones first (marked), then the recent one that is not open, then the commands.
  await expect(options(page).nth(0)).toContainText("repotailor");
  await expect(options(page).nth(0)).toContainText("open");
  await expect(options(page).nth(1)).toContainText("requesttailor");
  await expect(options(page).filter({ hasText: "requesttailor-review" })).toContainText("~/src/requesttailor-review");
  await expect(options(page).filter({ hasText: "requesttailor-review" })).not.toContainText("open");

  await page.keyboard.type("rpotl");
  await expect(options(page)).toHaveCount(1);
  await expect(options(page).first()).toContainText("repotailor");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("switcher")).toHaveCount(0);
  await expect(view(page)).toHaveAccessibleName("repotailor");
});

test("a recent repository that is not open opens as a tab; arrows choose; Escape closes", async ({ page }) => {
  await page.goto("/?open=1");
  await page.keyboard.press(`${mod}+p`);
  await page.keyboard.type("review");
  await expect(options(page)).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("switcher")).toHaveCount(0);

  await page.keyboard.press(`${mod}+p`);
  await expect(options(page).nth(0)).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowDown");
  await expect(options(page).nth(1)).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowUp");
  await expect(options(page).nth(0)).toHaveAttribute("aria-selected", "true");
  await page.keyboard.type("review");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("tablist", { name: "Repositories" }).getByRole("tab")).toHaveCount(2);
  await expect(view(page)).toHaveAccessibleName("requesttailor-review");
});

test("nothing matches: the list says so and Enter does nothing", async ({ page }) => {
  await page.goto("/?open=2");
  await page.keyboard.press(`${mod}+p`);
  await page.keyboard.type("zzzz");
  await expect(options(page)).toHaveCount(0);
  await expect(page.getByTestId("switcher")).toContainText("No matching repository");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("switcher")).toBeVisible();
});

test("works from the empty state too", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByTestId("empty-state")).toBeVisible();
  await page.keyboard.press(`${mod}+p`);
  await page.keyboard.type("^"); // matches nothing but keeps the box usable
  await page.keyboard.press("Escape");
  await page.keyboard.press(`${mod}+p`);
  await page.keyboard.type("requesttailor-review");
  await page.keyboard.press("Enter");
  await expect(view(page)).toHaveAccessibleName("requesttailor-review");
});

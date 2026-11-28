// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 7, strand B, gate point B-2: repository groups in the tab bar and the quick switcher, on
// the mock backend.

import { expect, test, type Page } from "@playwright/test";

const mod = process.platform === "darwin" ? "Meta" : "Control";
const tabs = (page: Page) => page.getByRole("tablist", { name: "Repositories" }).getByRole("tab");
const headers = (page: Page) => page.getByTestId("group-header");
const options = (page: Page) => page.getByTestId("switcher-option");

async function newGroup(page: Page, tab: string, name: string) {
  await tabs(page).filter({ hasText: tab }).first().click({ button: "right" });
  await page.getByRole("menuitem", { name: "New group…" }).click();
  await page.getByRole("textbox", { name: "Group name" }).fill(name);
  await page.keyboard.press("Enter");
}

test("a group is made from a tab, shown as a section, renamed, folded and deleted", async ({ page }) => {
  await page.goto("/?open=3");
  await expect(headers(page)).toHaveCount(0);
  await newGroup(page, "requesttailor-review", "Work");
  await expect(headers(page)).toHaveCount(1);
  await expect(headers(page).first()).toContainText("Work");
  await expect(headers(page).first()).toContainText("1/1");
  await expect(tabs(page)).toHaveCount(3);

  await page.getByRole("button", { name: "Group Work", exact: true }).click();
  await expect(page.getByRole("button", { name: "Group Work", exact: true })).toHaveAttribute("aria-expanded", "false");
  await expect(tabs(page)).toHaveCount(2);
  await page.getByRole("button", { name: "Group Work", exact: true }).click();
  await expect(tabs(page)).toHaveCount(3);

  await page.getByRole("button", { name: "Actions for group Work" }).click();
  await page.getByRole("menuitem", { name: "Rename…" }).click();
  await page.getByRole("textbox", { name: "Group name" }).fill("Office");
  await page.keyboard.press("Enter");
  await expect(headers(page).first()).toContainText("Office");

  await page.getByRole("button", { name: "Actions for group Office" }).click();
  await page.getByRole("menuitem", { name: "Delete group" }).click();
  await expect(headers(page)).toHaveCount(0);
  await expect(tabs(page)).toHaveCount(3);
});

test("tabs move between groups; a repository is in one group only", async ({ page }) => {
  await page.goto("/?open=3");
  await newGroup(page, "requesttailor-review", "One");
  await newGroup(page, "requesttailor-review", "Two");
  await expect(headers(page)).toHaveCount(2);
  await expect(headers(page).nth(0)).toContainText("0/0");
  await expect(headers(page).nth(1)).toContainText("1/1");
  await tabs(page).filter({ hasText: "requesttailor-review" }).click({ button: "right" });
  await page.getByRole("menuitem", { name: "Move to One" }).click();
  await expect(headers(page).nth(0)).toContainText("1/1");
  await expect(headers(page).nth(1)).toContainText("0/0");
  await tabs(page).filter({ hasText: "requesttailor-review" }).click({ button: "right" });
  await page.getByRole("menuitem", { name: "Remove from One" }).click();
  await expect(headers(page).nth(0)).toContainText("0/0");
});

test("a name that exists is refused and shown", async ({ page }) => {
  await page.goto("/?open=3");
  await newGroup(page, "requesttailor-review", "Work");
  await newGroup(page, "repotailor", "work");
  await expect(headers(page)).toHaveCount(1);
  await expect(page.getByRole("alert")).toContainText("exists");
});

test("closing a group closes its tabs, opening it brings them back", async ({ page }) => {
  await page.goto("/?open=3");
  await newGroup(page, "requesttailor-review", "Work");
  await tabs(page).filter({ hasText: "requesttailor" }).first().click({ button: "right" });
  await page.getByRole("menuitem", { name: "Move to Work" }).click();
  await expect(headers(page).first()).toContainText("2/2");

  await page.getByRole("button", { name: "Actions for group Work" }).click();
  await page.getByRole("menuitem", { name: "Close all" }).click();
  await expect(tabs(page)).toHaveCount(1);
  await expect(headers(page).first()).toContainText("0/2");

  await page.getByRole("button", { name: "Actions for group Work" }).click();
  await page.getByRole("menuitem", { name: "Open all" }).click();
  await expect(tabs(page)).toHaveCount(3);
  await expect(headers(page).first()).toContainText("2/2");
});

test("the quick switcher filters by group, with a prefix or a chip, closed repositories included", async ({ page }) => {
  await page.goto("/?open=2");
  await newGroup(page, "requesttailor", "Work");
  await page.getByRole("button", { name: "Actions for group Work" }).click();
  await page.getByRole("menuitem", { name: "Close all" }).click();

  await page.keyboard.press(`${mod}+p`);
  await page.keyboard.type("group:work");
  await expect(options(page)).toHaveCount(1);
  await expect(options(page).first()).toContainText("requesttailor");
  await expect(options(page).first()).not.toContainText("open");
  await page.keyboard.type(" zzz");
  await expect(options(page)).toHaveCount(0);
  await page.keyboard.press("Escape");

  await page.keyboard.press(`${mod}+p`);
  await expect(options(page).first()).toBeVisible();
  const all = await options(page).count();
  await page.getByTestId("switcher-group").click();
  await expect(page.getByRole("combobox", { name: "Repository" })).toHaveValue("group:Work ");
  await expect(options(page)).toHaveCount(1);
  expect(all).toBeGreaterThan(1);
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("requesttailor");
});

test("dragging a tab onto a group header puts it into the group", async ({ page }) => {
  await page.goto("/?open=3");
  await newGroup(page, "requesttailor-review", "Work");
  await tabs(page).filter({ hasText: "repotailor" }).dragTo(headers(page).first());
  await expect(headers(page).first()).toContainText("2/2");
});

test("the number shortcuts and Ctrl+Tab follow the order of the tab bar", async ({ page }) => {
  await page.goto("/?open=3");
  await newGroup(page, "repotailor", "Work");
  await tabs(page).filter({ hasText: "requesttailor-review" }).click({ button: "right" });
  await page.getByRole("menuitem", { name: "Move to Work" }).click();
  // On screen: requesttailor, then the group Work with repotailor and requesttailor-review.
  await expect(tabs(page).nth(0)).toContainText("requesttailor");
  const view = page.getByTestId("repository-view");
  await page.keyboard.press(`${mod}+1`);
  await expect(view).toHaveAccessibleName("requesttailor");
  await page.keyboard.press(`${mod}+2`);
  await expect(view).toHaveAccessibleName("repotailor");
  await page.keyboard.press("Control+Tab");
  await expect(view).toHaveAccessibleName("requesttailor-review");
  await page.keyboard.press("Control+Tab");
  await expect(view).toHaveAccessibleName("requesttailor");
  // A collapsed group is skipped.
  await page.getByRole("button", { name: "Group Work", exact: true }).click();
  await page.keyboard.press("Control+Tab");
  await expect(view).toHaveAccessibleName("requesttailor");
});

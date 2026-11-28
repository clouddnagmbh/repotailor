// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand B: the branch switcher (⌘B), gate point W8-4 and the click targets T-09 to T-12
// of docs/wellen/welle-8.md (section 12). The previous-branch operation comes from the `back`
// strand; here the mock remembers the move the way the reflog does.

import { expect, test, type Page } from "@playwright/test";

import { TARGETS, trackInputs } from "./support/input-count";

const mod = process.platform === "darwin" ? "Meta" : "Control";
const rows = (page: Page) => page.getByTestId("branch-option");
const input = (page: Page) => page.getByTestId("branch-input");

async function start(page: Page, query: string) {
  const inputs = await trackInputs(page);
  await page.goto(`/?open=1&branches=${query}`);
  await expect(page.getByTestId("repository-view")).toBeVisible();
  await inputs.reset();
  return inputs;
}

test("T-09: ⌘B, a few letters, Enter switches the branch (2 keys)", async ({ page }) => {
  const inputs = await start(page, "clean");
  await page.keyboard.press(`${mod}+b`);
  await expect(page.getByTestId("branch-switcher")).toBeVisible();
  await expect(input(page)).toBeFocused();
  await page.keyboard.type("auth");
  await expect(rows(page).first()).toContainText("feature/auth");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("branch-switcher")).toHaveCount(0);
  await inputs.expectAtMost(TARGETS["T-09"]!);

  await page.keyboard.press(`${mod}+b`);
  await expect(rows(page).filter({ has: page.getByTestId("pill-current") })).toContainText("feature/auth");
});

test("T-10: ⌘B, Enter goes back to the previous branch (2 keys); it is the first row", async ({ page }) => {
  await start(page, "clean");
  // One switch first, so there is a previous branch.
  await page.keyboard.press(`${mod}+b`);
  await page.keyboard.type("auth");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("branch-switcher")).toHaveCount(0);

  await page.keyboard.press(`${mod}+b`);
  await expect(rows(page).first()).toContainText("main");
  await expect(rows(page).first().getByTestId("pill-previous")).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("branch-switcher")).toHaveCount(0);
  await page.keyboard.press(`${mod}+b`);
  await expect(rows(page).filter({ has: page.getByTestId("pill-current") })).toContainText("main");
  // And the branch we left is now the previous one.
  await expect(rows(page).first()).toContainText("feature/auth");
});

test("T-10 counted: the way back is two keys", async ({ page }) => {
  const inputs = await trackInputs(page);
  await page.goto("/?open=1&branches=clean");
  await expect(page.getByTestId("repository-view")).toBeVisible();
  await page.keyboard.press(`${mod}+b`);
  await page.keyboard.type("auth");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("branch-switcher")).toHaveCount(0);
  await inputs.reset();
  await page.keyboard.press(`${mod}+b`);
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("branch-switcher")).toHaveCount(0);
  await inputs.expectAtMost(TARGETS["T-10"]!);
});

test("T-11: ⌘B, a new name, Enter on “Create from main” makes and checks out the branch (2 keys)", async ({ page }) => {
  const inputs = await start(page, "clean");
  await page.keyboard.press(`${mod}+b`);
  await page.keyboard.type("feature/checkout");
  const create = rows(page).filter({ hasText: "Create" });
  await expect(create).toHaveCount(1);
  await expect(create).toContainText("feature/checkout");
  await expect(create).toContainText("main");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("branch-switcher")).toHaveCount(0);
  await inputs.expectAtMost(TARGETS["T-11"]!);

  await page.keyboard.press(`${mod}+b`);
  await expect(rows(page).filter({ has: page.getByTestId("pill-current") })).toContainText("feature/checkout");
});

test("T-12: a remote branch without a local one is checked out as a tracking branch (2 keys)", async ({ page }) => {
  const inputs = await start(page, "clean,remote");
  await page.keyboard.press(`${mod}+b`);
  await page.keyboard.type("payments");
  await expect(rows(page).first()).toContainText("origin/feature/payments");
  await expect(rows(page).first().getByTestId("pill-remote")).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("branch-switcher")).toHaveCount(0);
  await inputs.expectAtMost(TARGETS["T-12"]!);

  await page.keyboard.press(`${mod}+b`);
  await expect(rows(page).filter({ has: page.getByTestId("pill-current") })).toContainText("feature/payments");
  // The remote row is gone: the local branch took its place.
  await expect(rows(page).filter({ hasText: "origin/feature/payments" })).toHaveCount(0);
});

test("W8-4: order, remote rows only without a local twin, tags only on input, one-line plan, row menu", async ({ page }) => {
  await start(page, "remote");
  await page.keyboard.press(`${mod}+b`);
  // Local branches before remote ones; no remote twin of main or feature/auth.
  const text = await rows(page).allInnerTexts();
  const firstRemote = text.findIndex((t) => t.includes("origin/"));
  const lastLocal = text.map((t) => !t.includes("origin/")).lastIndexOf(true);
  expect(firstRemote).toBeGreaterThan(lastLocal);
  expect(text.some((t) => /origin\/main/.test(t))).toBe(false);
  // Tags do not appear without input.
  await expect(rows(page).and(page.locator('[data-kind="tag"]'))).toHaveCount(0);

  // The highlighted row shows what Enter does, in one line.
  await page.keyboard.type("auth");
  await expect(page.getByTestId("branch-plan")).not.toBeEmpty();

  // ⌥Enter opens the row menu; Escape closes only the menu.
  await page.keyboard.press("Alt+Enter");
  await expect(page.getByTestId("branch-menu")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("branch-menu")).toHaveCount(0);
  await expect(page.getByTestId("branch-switcher")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("branch-switcher")).toHaveCount(0);
});

test("W8-4: parked changes show as a marker on the branch that holds them", async ({ page }) => {
  await start(page, "clean,parked");
  await page.keyboard.press(`${mod}+b`);
  const row = rows(page).filter({ hasText: "feature/auth" });
  await expect(row.getByTestId("pill-parked")).toContainText("3");
  await expect(rows(page).filter({ hasText: "main" }).getByTestId("pill-parked")).toHaveCount(0);
});

test("W8-4: Tab on the create row changes its start point", async ({ page }) => {
  await start(page, "clean");
  await page.keyboard.press(`${mod}+b`);
  await page.keyboard.type("feat");
  const create = rows(page).filter({ hasText: "Create" });
  await expect(create).toContainText("from main");
  await page.keyboard.press("Tab");
  await expect(create).toContainText("from feature/auth");
});

for (const scheme of ["light", "dark"] as const) {
  test(`the branch switcher in ${scheme}`, async ({ page }, info) => {
    await page.emulateMedia({ colorScheme: scheme });
    await start(page, "clean,remote,parked");
    await page.keyboard.press(`${mod}+b`);
    await expect(page.getByTestId("branch-switcher")).toBeVisible();
    await page.screenshot({ path: info.outputPath(`branch-switcher-${scheme}.png`) });
  });
}

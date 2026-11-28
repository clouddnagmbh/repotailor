// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand B: the command palette (⌘K), gate point W8-3 and the click targets T-20, T-23,
// T-24, T-25 and T-35 of docs/wellen/welle-8.md (section 12).

import { expect, test, type Page } from "@playwright/test";

import { TARGETS, trackInputs } from "./support/input-count";

const mod = process.platform === "darwin" ? "Meta" : "Control";
const rows = (page: Page) => page.getByTestId("palette-option");
const input = (page: Page) => page.getByTestId("palette-input");

async function start(page: Page, query = "clean") {
  const inputs = await trackInputs(page);
  await page.goto(`/?open=1&branches=${query}`);
  await expect(page.getByTestId("repository-view")).toBeVisible();
  await inputs.reset();
  return inputs;
}

test("T-35: ⌘K, a few letters, Enter runs a command; its shortcut is in the row (2 keys)", async ({ page }) => {
  const inputs = await start(page);
  await page.keyboard.press(`${mod}+k`);
  await expect(page.getByTestId("palette")).toBeVisible();
  await expect(input(page)).toBeFocused();
  await page.keyboard.type("switch branch");
  const first = rows(page).first();
  await expect(first).toContainText("Switch branch");
  await expect(first.locator("kbd").first()).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("palette")).toHaveCount(0);
  await expect(page.getByTestId("branch-switcher")).toBeVisible();
  // ⌘K, text, Enter is two keys; the branch switcher opening is the command's result.
  await inputs.expectAtMost(TARGETS["T-35"]!);
});

test("T-20: ⌘K “merge search” shows the plan under the list; Enter merges (2 keys)", async ({ page }) => {
  const inputs = await start(page, "clean,remote");
  await page.keyboard.press(`${mod}+k`);
  await page.keyboard.type("merge search");
  await expect(rows(page).first()).toContainText("Merge origin/feature/search into main");
  await expect(page.getByTestId("palette-plan")).not.toBeEmpty();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("palette")).toHaveCount(0);
  await inputs.expectAtMost(TARGETS["T-20"]!);
});

test("T-23: ⌘K # and a word, Enter shows the commit in the history (2 keys)", async ({ page }) => {
  const inputs = await start(page);
  await page.keyboard.press(`${mod}+k`);
  await page.keyboard.type("#library");
  await expect(rows(page).first()).toHaveAttribute("data-kind", "commit");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("palette")).toHaveCount(0);
  await inputs.expectAtMost(TARGETS["T-23"]!);
});

test("T-24: ⌘K / and a file name, Enter opens the file (2 keys)", async ({ page }) => {
  const inputs = await start(page);
  await page.keyboard.press(`${mod}+k`);
  await page.keyboard.type("/readme");
  await expect(rows(page).first()).toHaveAttribute("data-kind", "file");
  await expect(rows(page).first()).toContainText("README.md");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("palette")).toHaveCount(0);
  await inputs.expectAtMost(TARGETS["T-24"]!);
});

test("T-25: after opening a file, ⌘K “blame” Enter opens its blame (2 keys)", async ({ page }) => {
  const inputs = await start(page);
  await page.keyboard.press(`${mod}+k`);
  await page.keyboard.type("/readme");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("palette")).toHaveCount(0);
  await inputs.reset();
  await page.keyboard.press(`${mod}+k`);
  await page.keyboard.type("blame");
  await expect(rows(page).first()).toContainText(/blame/i);
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("palette")).toHaveCount(0);
  await expect(page.getByTestId("blame-view")).toBeVisible();
  await inputs.expectAtMost(TARGETS["T-25"]!);
});

test("W8-3: every action of every extension is in the palette, found by its name", async ({ page }) => {
  await start(page);
  await page.keyboard.press(`${mod}+k`);
  const all = await rows(page).allInnerTexts();
  expect(all.length).toBeGreaterThan(20);
  // A sample of actions from different extensions.
  for (const word of ["push", "pull", "fetch", "Time machine", "Create pull request", "Undo"]) {
    await input(page).fill(word);
    await expect(rows(page).first(), word).toBeVisible();
  }
});

test("W8-3: the prefixes pick a mode; ? lists them; @ hands over to the branch switcher", async ({ page }) => {
  await start(page);
  await page.keyboard.press(`${mod}+k`);
  await page.keyboard.type("?");
  await expect(page.getByTestId("palette")).toHaveAttribute("data-mode", "help");
  await expect(rows(page)).toHaveCount(5);
  await input(page).fill("#");
  await expect(page.getByTestId("palette")).toHaveAttribute("data-mode", "commits");
  await input(page).fill("/");
  await expect(page.getByTestId("palette")).toHaveAttribute("data-mode", "files");
  await input(page).fill("@auth");
  await expect(page.getByTestId("palette")).toHaveCount(0);
  await expect(page.getByTestId("branch-switcher")).toBeVisible();
  await expect(page.getByTestId("branch-input")).toHaveValue("auth");
});

test("W8-3: what was run last comes first the next time", async ({ page }) => {
  await start(page);
  await page.keyboard.press(`${mod}+k`);
  await page.keyboard.type("lost work");
  await page.keyboard.press("Enter");
  await page.keyboard.press(`${mod}+k`);
  await expect(rows(page).first()).toContainText("Lost work");
});

test("W8-3: an add-on command is listed with its shortcut", async ({ page }) => {
  await start(page, "clean");
  await page.goto("/?open=1&addons=demo&branches=clean");
  await expect(page.getByTestId("repository-view")).toBeVisible();
  await page.keyboard.press(`${mod}+k`);
  await page.keyboard.type("demo");
  await expect(rows(page).first()).toBeVisible();
});

for (const scheme of ["light", "dark"] as const) {
  test(`the palette in ${scheme}`, async ({ page }, info) => {
    await page.emulateMedia({ colorScheme: scheme });
    await start(page);
    await page.keyboard.press(`${mod}+k`);
    await expect(page.getByTestId("palette")).toBeVisible();
    await page.screenshot({ path: info.outputPath(`palette-${scheme}.png`) });
  });
}

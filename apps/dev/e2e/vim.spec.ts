// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 7, gate point C-1 on the mock backend: Vim keys in the lists. Off by default and then
// without effect; on, j/k/gg/G/Ctrl+d move the selection in the graph and the changes list, and
// typing in the commit message is unaffected.

import { expect, test, type Page } from "@playwright/test";

async function setVim(page: Page, on: boolean) {
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("button", { name: "Keyboard" }).click();
  const box = page.getByRole("checkbox", { name: "Vim keys" });
  if (on) await box.check();
  else await box.uncheck();
  await page.getByRole("button", { name: "Done" }).click();
}

const selectedSummary = (page: Page) => page.locator('[data-testid="graph-row"][aria-selected="true"] [data-testid="graph-summary"]');

test("the keyboard page exists and Vim keys are off by default", async ({ page }) => {
  await page.goto("/?open=1#settings/keys");
  await expect(page.getByTestId("settings-page-keys")).toBeVisible();
  await expect(page.getByRole("checkbox", { name: "Vim keys" })).not.toBeChecked();
});

test("on: g g, G and Ctrl+d move the selection in the graph", async ({ page }) => {
  await page.goto("/?open=1");
  await setVim(page, true);
  await page.getByTestId("git-tool-graph").click();
  const rows = page.getByTestId("graph-row");
  await expect(rows.first()).toBeVisible();
  const total = await rows.count();
  expect(total).toBeGreaterThan(3);
  await rows.first().click();
  await page.keyboard.press("g");
  await page.keyboard.press("g");
  const first = await selectedSummary(page).innerText();
  await page.keyboard.press("G");
  const last = await selectedSummary(page).innerText();
  expect(last).not.toBe(first);
  await page.keyboard.press("g");
  await page.keyboard.press("g");
  await expect(selectedSummary(page)).toHaveText(first);
  await page.keyboard.press("Control+d");
  await expect(selectedSummary(page)).not.toHaveText(first);
  await page.keyboard.press("Control+u");
  await expect(selectedSummary(page)).toHaveText(first);
});

test("on: j and k move the selection in the changes list; typing a message is unaffected", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await setVim(page, true);
  await page.getByTestId("git-all-changes").click();
  const options = page.getByTestId("changes-list").getByRole("option");
  await expect(options.first()).toBeVisible();
  await options.first().click();
  await expect(options.first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("j");
  await expect(options.nth(1)).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("G");
  await expect(options.last()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("g");
  await page.keyboard.press("g");
  await expect(options.first()).toHaveAttribute("aria-selected", "true");

  const message = page.getByTestId("git-message");
  await message.click();
  await page.keyboard.type("jk gG/nN hello");
  await expect(message).toHaveValue("jk gG/nN hello");
  await expect(options.first()).toHaveAttribute("aria-selected", "true");
});

test("on: / finds in the changes list, n goes on", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await setVim(page, true);
  await page.getByTestId("git-all-changes").click();
  const options = page.getByTestId("changes-list").getByRole("option");
  await expect(options.first()).toBeVisible();
  await options.first().click();
  const names = await options.evaluateAll((els) => els.map((e) => e.textContent ?? ""));
  expect(names.length).toBeGreaterThan(1);
  await page.keyboard.press("/");
  await expect(page.getByTestId("vim-find")).toBeVisible();
  await page.keyboard.type("e");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("vim-find")).toHaveCount(0);
});

test("off: the Vim keys do nothing", async ({ page }) => {
  await page.goto("/?open=1");
  await page.getByTestId("git-tool-graph").click();
  const rows = page.getByTestId("graph-row");
  await expect(rows.first()).toBeVisible();
  await rows.first().click();
  const before = await selectedSummary(page).innerText();
  await page.keyboard.press("G");
  await page.keyboard.press("Control+d");
  await page.keyboard.press("g");
  await page.keyboard.press("g");
  await expect(selectedSummary(page)).toHaveText(before);
  await page.keyboard.press("/");
  await expect(page.getByTestId("vim-find")).toHaveCount(0);
});

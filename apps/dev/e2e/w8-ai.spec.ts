// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand F: AI at the place of the task (docs/wellen/welle-8.md, 9 and 13; gate point W8-8; click
// targets T-07 and T-33) on the mock AI (recorded answers, no provider, no network). The mock counts the
// calls it really received (`window.rptAiCalls`), so "nothing is sent without Send" is a number.

import { expect, test, type Page } from "@playwright/test";

import { TARGETS, trackInputs } from "./support/input-count";

const mod = process.platform === "darwin" ? "Meta" : "Control";
const calls = (page: Page) => page.evaluate(() => (window as unknown as { rptAiCalls: () => number }).rptAiCalls());
// The sparkle of the commit box (slot `assist` of the region `commit-box`, drawn by strand C's box).
const box = (page: Page) => page.getByTestId("ai-suggest");
async function sparkle(page: Page): Promise<void> {
  await expect(box(page)).toBeVisible();
  await box(page).click();
}
const consent = (page: Page) => page.getByTestId("ai-consent");
const message = (page: Page) => page.getByTestId("git-message");
const READY = "/?open=1&identity=1&ai=configured";

test("T-07 the sparkle suggests a message: one click, Enter in the popover, the text streams into the field", async ({ page }) => {
  const inputs = await trackInputs(page);
  await page.goto(READY);
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await inputs.reset();

  await sparkle(page);
  await expect(consent(page)).toBeVisible();
  await expect(page.getByTestId("ai-consent-line")).toContainText("api.anthropic.com · claude-sonnet-5-5");
  await expect(page.getByTestId("ai-consent-line")).toContainText("1 secret masked");
  expect(await calls(page)).toBe(0);
  await page.keyboard.press("Enter");

  await expect(message(page)).toHaveValue(/^docs: describe the project in the README\n\nThe README now says/);
  await expect(consent(page)).toHaveCount(0);
  // No dialog, no "Use message" step.
  await expect(page.getByTestId("ai-task")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Use message" })).toHaveCount(0);
  expect(await calls(page)).toBe(1);
  await inputs.expectAtMost(TARGETS["T-07"]!);
});

test("the answer streams into the field word by word", async ({ page }) => {
  await page.goto(READY);
  await sparkle(page);
  await page.keyboard.press("Enter");
  await expect(message(page)).toHaveValue(/^docs/);
  const partial = await message(page).inputValue();
  expect(partial.length).toBeLessThan("docs: describe the project in the README\n\nThe README now says what the demo does and how to run it.".length);
  await expect(message(page)).toHaveValue(/how to run it\.$/);
});

test("⌘⇧G is the same in one key, and every call asks again", async ({ page }) => {
  const inputs = await trackInputs(page);
  await page.goto(READY);
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await inputs.reset();
  await page.keyboard.press(`${mod}+Shift+G`);
  await expect(consent(page)).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(message(page)).toHaveValue(/how to run it\.$/);
  await inputs.expectAtMost({ keys: 2, clicks: 0 });

  // Confirmed before: the next call still shows the popover.
  await message(page).fill("");
  await page.keyboard.press(`${mod}+Shift+G`);
  await expect(consent(page)).toBeVisible();
  expect(await calls(page)).toBe(1);
  await page.keyboard.press("Enter");
  await expect(message(page)).toHaveValue(/how to run it\.$/);
  expect(await calls(page)).toBe(2);
});

test("without Send nothing is sent: Escape and Cancel close the popover, the field stays as it was", async ({ page }) => {
  await page.goto(READY);
  await message(page).fill("my own words");
  await sparkle(page);
  await expect(consent(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(consent(page)).toHaveCount(0);
  await sparkle(page);
  await page.getByTestId("ai-consent-cancel").click();
  await expect(consent(page)).toHaveCount(0);
  await page.waitForTimeout(300);
  expect(await calls(page)).toBe(0);
  await expect(message(page)).toHaveValue("my own words");
});

test("Escape while it streams stops the call and puts the old text back", async ({ page }) => {
  await page.goto(READY);
  await message(page).fill("my own words");
  await sparkle(page);
  await page.keyboard.press("Enter");
  await expect(message(page)).toHaveValue(/^docs/);
  await page.keyboard.press("Escape");
  await expect(message(page)).toHaveValue("my own words");
  await page.waitForTimeout(300);
  await expect(message(page)).toHaveValue("my own words");
});

test("Escape and ⌘Z in the field restore the old text after the answer", async ({ page }) => {
  await page.goto(READY);
  await message(page).fill("my own words");
  await sparkle(page);
  await page.keyboard.press("Enter");
  await expect(message(page)).toHaveValue(/how to run it\.$/);
  await message(page).focus();
  await page.keyboard.press("Escape");
  await expect(message(page)).toHaveValue("my own words");

  await sparkle(page);
  await page.keyboard.press("Enter");
  await expect(message(page)).toHaveValue(/how to run it\.$/);
  await message(page).focus();
  await page.keyboard.press(`${mod}+z`);
  await expect(message(page)).toHaveValue("my own words");
});

test("an edited answer is not touched by Escape", async ({ page }) => {
  await page.goto(READY);
  await sparkle(page);
  await page.keyboard.press("Enter");
  await expect(message(page)).toHaveValue(/how to run it\.$/);
  await message(page).focus();
  await page.keyboard.type(" edited");
  await page.keyboard.press("Escape");
  await expect(message(page)).toHaveValue(/ edited$/);
});

test("“Show what is sent” opens the exact call, and Send there sends", async ({ page }) => {
  await page.goto(READY);
  await sparkle(page);
  await page.getByTestId("ai-consent-show").click();
  await expect(page.getByTestId("ai-preview")).toBeVisible();
  await expect(page.getByTestId("ai-preview-remember")).toHaveCount(0);
  await expect(page.getByTestId("ai-preview-readable")).toContainText("***");
  expect(await calls(page)).toBe(0);
  await page.getByTestId("ai-preview-send").click();
  await expect(message(page)).toHaveValue(/how to run it\.$/);
  expect(await calls(page)).toBe(1);
});

test("T-33 explain a commit: the Explain button, then Send; the answer streams and can be copied", async ({ page }) => {
  const inputs = await trackInputs(page);
  await page.goto(READY);
  await page.getByTestId("place-history").click();
  await page.getByTestId("graph-row").first().click();
  const explain = page.getByRole("button", { name: /^Explain$/ }).first();
  await expect(explain).toBeVisible();
  await inputs.reset();
  await explain.click();
  await expect(consent(page)).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("ai-explain-text")).toContainText("makes the README describe the project");
  await expect(page.getByTestId("ai-explain-copy")).toBeVisible();
  // Open + Send: decision 4 keeps the consent of every call, so the single click of the table is the opening one.
  await inputs.expectAtMost({ actions: 2 });
  // The answer is in the inspector's tab "Explain", not in a dialog.
  await expect(page.getByTestId("inspector-tab-explain")).toHaveAttribute("aria-selected", "true");
  await expect(page.getByTestId("inspector").getByTestId("ai-explain-text")).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("the sparkle of the context bar opens the palette with the AI actions only", async ({ page }) => {
  await page.goto(READY);
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await page.getByTestId("ai-toolbar").click();
  const palette = page.getByTestId("palette");
  await expect(palette).toHaveAccessibleName("AI actions");
  const rows = palette.getByTestId("palette-option");
  await expect(rows.first()).toBeVisible();
  const names = await rows.allTextContents();
  expect(names.length).toBeGreaterThan(0);
  expect(names.every((n) => /explain|suggest|message|AI/i.test(n))).toBe(true);
  await page.keyboard.press("Escape");
  await page.keyboard.press("ControlOrMeta+k");
  await expect(palette).toHaveAccessibleName("Command palette");
});

test("⌘⇧E explains the selection (the open changes when nothing is selected)", async ({ page }) => {
  await page.goto(READY);
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await page.keyboard.press(`${mod}+Shift+E`);
  await expect(consent(page)).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("ai-explain-text")).toContainText("working copy");
  expect(await calls(page)).toBe(1);
});

test("⌘⇧E explains the commit selected in the graph; the inspector does not open by itself", async ({ page }) => {
  await page.goto(`${READY}&scenario=clean`);
  await expect(page.getByTestId("history-main")).toBeVisible();
  await page.getByTestId("graph-row").first().click();
  // The graph shows the details itself: no second copy in the inspector.
  await expect(page.getByTestId("inspector")).toHaveCount(0);
  await page.keyboard.press(`${mod}+Shift+E`);
  await expect(consent(page)).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("ai-explain-text")).toContainText("makes the README describe the project");
  await expect(page.getByTestId("ai-explain-text")).not.toContainText("working copy");
  expect(await calls(page)).toBe(1);
});

test("explain can be stopped; the text so far stays", async ({ page }) => {
  await page.goto(READY);
  await page.keyboard.press(`${mod}+Shift+E`);
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("ai-explain-text")).toBeVisible();
  await page.getByTestId("ai-explain-stop").click();
  await expect(page.getByTestId("ai-explain-message")).toContainText("Stopped");
  await expect(page.getByTestId("ai-explain-copy")).toBeVisible();
});

test("not set up: no sparkle, a key press says how to set it up, and the setup opens", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await expect(page.getByRole("button", { name: /suggest (a commit )?message/i })).toHaveCount(0);
  await page.keyboard.press(`${mod}+Shift+E`);
  await expect(page.getByTestId("ai-notice")).toContainText("set up a provider with your own key");
  await expect(consent(page)).toHaveCount(0);
  await page.getByTestId("ai-notice-setup").click();
  await expect(page.getByTestId("ai-add-profile")).toBeVisible();
  expect(await calls(page)).toBe(0);
});

test("off for this repository: nothing is sent, and it can be turned on again", async ({ page }) => {
  await page.goto("/?open=1&identity=1&ai=off");
  await page.keyboard.press(`${mod}+Shift+E`);
  await expect(page.getByTestId("ai-notice")).toContainText("turned off");
  await page.getByTestId("ai-notice-turn-on").click();
  await page.keyboard.press(`${mod}+Shift+E`);
  await expect(consent(page)).toBeVisible();
});

test("the settings have no “when to show the preview” choice: every call asks", async ({ page }) => {
  await page.goto("/?open=1&identity=1&ai=configured#settings/ai");
  await page.getByTestId("ai-configure").click();
  await expect(page.getByTestId("ai-add-profile")).toBeVisible();
  await expect(page.getByTestId("ai-preview-mode")).toHaveCount(0);
});

test("without add-ons the core shows no trace of anything but its own AI", async ({ page }) => {
  await page.goto(READY);
  await page.getByTestId("place-history").click();
  await page.getByTestId("graph-row").first().click();
  await expect(page.getByRole("button", { name: /^Explain$/ }).first()).toBeVisible();
  const text = await page.locator("body").innerText();
  expect(text).not.toMatch(/\bPro\b|upgrade|licen[cs]e|subscription/i);
  await expect(page.getByRole("button", { name: /compose|ask the history|review changes/i })).toHaveCount(0);
});

for (const scheme of ["light", "dark"] as const) {
  test(`screenshots: the consent popover and an answer, ${scheme}`, async ({ page }, info) => {
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto(READY);
    await sparkle(page);
    await expect(consent(page)).toBeVisible();
    await info.attach(`consent-${scheme}`, { body: await page.screenshot(), contentType: "image/png" });
    await page.keyboard.press("Enter");
    await expect(message(page)).toHaveValue(/how to run it\.$/);
    await info.attach(`suggested-${scheme}`, { body: await page.screenshot(), contentType: "image/png" });
  });
}

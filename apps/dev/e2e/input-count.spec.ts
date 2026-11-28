// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The counter of real inputs (wave 8, interface): typing is free, chords, Enter and clicks are not.

import { expect, test } from "@playwright/test";

import { trackInputs } from "./support/input-count";

test("counts presses and chords, not typed text", async ({ page }) => {
  const inputs = await trackInputs(page);
  await page.goto("/?open=1&identity=1");
  const field = page.getByTestId("git-message");
  await expect(field).toBeVisible();
  await inputs.reset();

  await field.click(); // 1 click
  await page.keyboard.type("Describe the change"); // typing in a field: free
  await page.keyboard.press("Backspace"); // free in a field
  await page.keyboard.press("Shift+Home"); // a key in a field that is not typing: 1
  expect(await inputs.read()).toEqual({ clicks: 1, keys: 1, actions: 2 });

  await page.keyboard.press("Escape"); // 1
  await page.mouse.click(5, 5, { button: "right" }); // 1 (right click is a press)
  const totals = await inputs.expectAtMost({ actions: 4, clicks: 2 });
  expect(totals.actions).toBe(4);
});

test("does not count synthetic events", async ({ page }) => {
  const inputs = await trackInputs(page);
  await page.goto("/?open=1");
  await inputs.reset();
  await page.evaluate(() => {
    document.body.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "k", metaKey: true, bubbles: true }));
  });
  expect(await inputs.read()).toEqual({ clicks: 0, keys: 0, actions: 0 });
});

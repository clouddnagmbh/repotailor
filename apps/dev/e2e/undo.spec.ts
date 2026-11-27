// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 2, gate point B-6 on the mock backend: ⌘/Ctrl+Z takes the last operation of the active
// repository back, ⇧⌘Z/Ctrl+Shift+Z does it again; inside a text field the keys belong to the
// field; after each operation "Undo" stands in the status bar for a few seconds; a stale
// operation shows the reason instead of being taken back.

import { expect, test, type Page } from "@playwright/test";

const message = (page: Page) => page.getByTestId("git-message");
const hint = (page: Page) => page.getByTestId("undo-hint");
const firstCommit = (page: Page) => page.getByTestId("git-log-row").first();

/** Commits the first of the changed files with `text` through the commit form. */
async function commitOne(page: Page, text: string) {
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await page.getByTestId("git-file-check").nth(1).uncheck();
  await page.getByTestId("git-file-check").nth(2).uncheck();
  await message(page).fill(text);
  await page.getByTestId("git-commit").click();
  await expect(firstCommit(page)).toContainText(text);
}

/** Moves the focus out of every text field (the shortcuts are the app's again). */
async function leaveFields(page: Page) {
  await page.getByTestId("repository-view").click({ position: { x: 5, y: 5 } });
}

test("B-6 after an operation the status bar offers Undo for a few seconds", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await commitOne(page, "Undo me");
  await expect(hint(page)).toBeVisible();
  await expect(page.getByTestId("undo-hint-undo")).toHaveText("Undo");
  // It goes away by itself.
  await expect(hint(page)).toHaveCount(0, { timeout: 10_000 });
});

test("B-6 ⌘/Ctrl+Z takes the operation back, ⇧⌘Z/Ctrl+Shift+Z does it again", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await commitOne(page, "Back and forth");
  await leaveFields(page);

  await page.keyboard.press("ControlOrMeta+z");
  await expect(page.getByTestId("undo-hint-text")).toContainText("Undid:");
  await expect(firstCommit(page)).not.toContainText("Back and forth");
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await expect(page.getByTestId("undo-hint-redo")).toBeVisible();

  await page.keyboard.press("ControlOrMeta+Shift+z");
  await expect(page.getByTestId("undo-hint-text")).toContainText("Redid:");
  await expect(firstCommit(page)).toContainText("Back and forth");
  await expect(page.getByTestId("git-file")).toHaveCount(2);

  // The button in the hint does the same as the keys.
  await page.getByTestId("undo-hint-undo").click();
  await expect(firstCommit(page)).not.toContainText("Back and forth");
  await page.getByTestId("undo-hint-redo").click();
  await expect(firstCommit(page)).toContainText("Back and forth");
});

test("B-6 inside a text field the keys belong to the field", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await commitOne(page, "Stays");
  await message(page).click();
  await page.keyboard.type("typed");
  await expect(message(page)).toHaveValue("typed");
  await page.keyboard.press("ControlOrMeta+z");
  // The field took its own undo; the commit is still there and nothing was refused.
  await expect(message(page)).not.toHaveValue("typed");
  await expect(firstCommit(page)).toContainText("Stays");
  await expect(page.getByTestId("undo-hint-text")).not.toContainText("Undid:");
});

test("B-6 a stale operation shows why it is not taken back", async ({ page }) => {
  await page.goto("/?open=1&identity=1&outside=1");
  await commitOne(page, "Then someone else");
  await page.evaluate(() => (window as unknown as { gtCommitOutside: () => Promise<void> }).gtCommitOutside());
  await leaveFields(page);
  await page.keyboard.press("ControlOrMeta+z");
  await expect(page.getByTestId("undo-hint")).toHaveClass(/refused/);
  await expect(page.getByTestId("undo-hint-text")).toContainText("Cannot undo: The repository changed since");
  await expect(firstCommit(page)).toContainText("Then someone else");
});

test("B-6 with nothing done there is nothing to undo", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await leaveFields(page);
  await page.keyboard.press("ControlOrMeta+z");
  await expect(page.getByTestId("undo-hint-text")).toHaveText("Nothing to undo.");
});

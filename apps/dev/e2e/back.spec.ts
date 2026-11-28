// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, "Back": after a branch switch the status bar, the repository's actions and the quick
// switcher offer "Back to <branch>", one click back (B-5); the views of a tab have a history
// with back and forward buttons, keys and mouse buttons (B-6). On the mock; the real switch and
// its undo against real `git`: `cargo test -p rpt-app --test back`.

import { expect, test, type Page } from "@playwright/test";

const showing = (page: Page, kind: string) => page.locator(`[data-testid="git-view"][data-kind="${kind}"]`);

async function openGraph(page: Page) {
  await page.getByTestId("place-history").click();
  await expect(showing(page, "graph")).toBeVisible();
}

async function openChanges(page: Page) {
  await page.getByTestId("place-changes").click();
  await expect(showing(page, "changes")).toBeVisible();
}

const branch = (page: Page) => page.getByTestId("branch-button");

async function switchTo(page: Page, name: string) {
  await branch(page).click();
  await page.getByTestId("branch-input").fill(name);
  await page.keyboard.press("Enter");
  await expect(branch(page)).toContainText(name);
}

// The status bar, the context bar, the palette and the key dispatch are rendered by the shell
// (strands A and B of wave 8) from `app.regions`.
test("B-5 after a switch, one click goes back; again goes forth", async ({ page }) => {
  await page.goto("/?open=1&identity=1&scenario=clean&localbranches=side");
  await expect(branch(page)).toContainText("main");
  // Nothing to go back to before the first switch.
  await expect(page.getByTestId("back-hint")).toHaveCount(0);

  await switchTo(page, "side");
  const hint = page.getByTestId("back-hint");
  await expect(hint).toHaveText("↩ Back to main");
  await hint.click();
  await expect(branch(page)).toContainText("main");
  // The way back is itself a switch: the next "Back" returns to `side`.
  await expect(hint).toHaveText("↩ Back to side");
  await hint.click();
  await expect(branch(page)).toContainText("side");
});

test("B-5 the shortcut and the repository action go back", async ({ page }) => {
  await page.goto("/?open=1&identity=1&scenario=clean&localbranches=side");
  await switchTo(page, "side");
  const mod = process.platform === "darwin" ? "Meta" : "Control";
  await page.keyboard.press(`${mod}+Shift+B`);
  await expect(branch(page)).toContainText("main");

  await page.getByRole("button", { name: "More repository actions" }).click();
  await page.getByRole("menuitem", { name: "Back to side" }).click();
  await expect(branch(page)).toContainText("side");
});

test("B-6 the views of a tab have a history: buttons, keys and mouse buttons", async ({ page }) => {
  await page.goto("/?open=1&identity=1&scenario=clean");
  const back = page.getByTestId("nav-back");
  const forward = page.getByTestId("nav-forward");
  await expect(back).toBeDisabled();
  await expect(forward).toBeDisabled();

  // Open two views from the panel: the graph and all changes.
  await openGraph(page);
  await openChanges(page);
  await expect(back).toBeEnabled();
  await expect(forward).toBeDisabled();

  await back.click();
  await expect(showing(page, "graph")).toBeVisible();
  await expect(forward).toBeEnabled();
  await forward.click();
  await expect(showing(page, "changes")).toBeVisible();

  // Keys (⌘[ and ⌘] on macOS, Alt+Left and Alt+Right elsewhere).
  const [prev, next] = process.platform === "darwin" ? ["Meta+[", "Meta+]"] : ["Alt+ArrowLeft", "Alt+ArrowRight"];
  await page.keyboard.press(prev);
  await expect(showing(page, "graph")).toBeVisible();
  await page.keyboard.press(next);
  await expect(showing(page, "changes")).toBeVisible();

  // The mouse's back and forward buttons.
  await page.dispatchEvent("body", "mouseup", { button: 3 });
  await expect(showing(page, "graph")).toBeVisible();
  await page.dispatchEvent("body", "mouseup", { button: 4 });
  await expect(showing(page, "changes")).toBeVisible();
});

test("B-6 the window", async ({ page }) => {
  await page.goto("/?open=2&identity=1&scenario=clean");
  await openGraph(page);
  await openChanges(page);
  await expect(page.getByTestId("nav-back")).toBeEnabled();

  // One history for the window: going back from the second tab's default view returns to the
  // last view of the first tab, and once more to the one before.
  await page.getByRole("tab").nth(1).click();
  await page.getByTestId("nav-back").click();
  await expect(showing(page, "changes")).toBeVisible();
  await page.getByTestId("nav-back").click();
  await expect(showing(page, "graph")).toBeVisible();
});

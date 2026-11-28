// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 5, gate points W5-2 and W5-4 on the mock backend: the demo add-on of the harness
// (`?addons=demo`) hooks an action into the changes, a settings page and a panel into the app; and
// without it nothing of the extension points is visible.

import { expect, test } from "@playwright/test";

const toggle = (page: import("@playwright/test").Page) => page.getByTestId("inspector-toggle");

test("W5-2 the demo add-on adds an action in the changes, a settings page and a panel", async ({ page }) => {
  await page.goto("/?open=1&addons=demo");

  await page.getByTestId("git-all-changes").click();
  // The badge of the action is a pill after its label (kit 0.6.1).
  await expect(page.getByTestId("extension-action-badge")).toHaveText("Demo");
  await page.getByRole("button", { name: "Demo: note these changes" }).click();
  await expect(page.getByRole("alert")).toContainText("Demo action on");

  // The panel opens and closes with the button and with the shortcut.
  await expect(page.getByTestId("assistant-panel")).toHaveCount(0);
  await toggle(page).click();
  await page.getByTestId("inspector-tab-demo").click();
  await expect(page.getByTestId("demo-panel")).toContainText("Repository:");
  await page.keyboard.press("ControlOrMeta+Shift+A");
  await expect(page.getByTestId("assistant-panel")).toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+Shift+A");
  await expect(page.getByTestId("inspector-tab-demo")).toBeVisible();
  await expect(page.getByTestId("assistant-panel")).toBeVisible();
  await toggle(page).click();
  await expect(page.getByTestId("assistant-panel")).toHaveCount(0);

  // The settings page comes after the app's own.
  await page.keyboard.press("ControlOrMeta+,");
  const pages = page.getByRole("navigation", { name: "Settings pages" }).getByRole("button");
  const names = await pages.allTextContents();
  expect(names.at(-1)).toBe("Demo add-on");
  await pages.last().click();
  await expect(page.getByTestId("demo-page")).toContainText("Backend: mock");
});

test("W6-11 an add-on's status item shows after the app's own, and nothing without add-ons", async ({ page }) => {
  await page.goto("/?open=1&addons=demo");
  const item = page.getByTestId("demo-status");
  await expect(item).toContainText("Demo:");
  // After the app's own items (undo hint on the left, LFS and terminal on the right), before the backend kind.
  const order = await page.locator("footer.status .right").evaluate((f) => [...f.children].map((c) => c.getAttribute("data-testid") ?? c.className));
  expect(order.indexOf("status-item-demo")).toBeGreaterThanOrEqual(0);
  expect(order[order.length - 1]).toMatch(/^kind/);
  await page.goto("/?open=1");
  await expect(page.getByTestId("repository-view")).toBeVisible();
  await expect(page.getByTestId("demo-status")).toHaveCount(0);
});

test("W5-2 an add-on action opens its own settings page with openSettings", async ({ page }) => {
  await page.goto("/?open=1&addons=demo");
  await page.getByTestId("git-all-changes").click();
  await page.getByRole("button", { name: "Demo: open its settings" }).click();
  await expect(page.getByTestId("settings")).toBeVisible();
  await expect(page.getByTestId("demo-page")).toContainText("Backend: mock");
  await expect(page).toHaveURL(/#settings\/demo$/);
});

test("W5-4 without an add-on there is no panel button, no suggestion and the shortcut does nothing", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await expect(page.getByTestId("repository-view")).toBeVisible();
  await expect(page.getByTestId("inspector-tab-demo")).toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+Shift+A");
  await expect(page.getByTestId("assistant-panel")).toHaveCount(0);
  await expect(page.getByRole("complementary", { name: "Panels" })).toHaveCount(0);

  await page.getByTestId("git-all-changes").click();
  await expect(page.getByTestId("git-tool-graph")).toBeVisible();
  await expect(page.getByRole("button", { name: /Demo/ })).toHaveCount(0);

  // The rebase editor shows no "Suggest" button.
  await page.getByTestId("git-tool-graph").click();
  await expect(page.getByTestId("graph-row").first()).toBeVisible();
  await page
    .getByTestId("graph-row")
    .filter({ has: page.getByTestId("graph-summary").getByText("Extend the library", { exact: true }) })
    .first()
    .click({ button: "right" });
  await page.getByRole("menuitem", { name: "Interactive rebase from here…" }).click();
  await expect(page.getByTestId("rebase-editor")).toBeVisible();
  await expect(page.getByTestId("rebase-row")).toHaveCount(2);
  await expect(page.getByTestId("rebase-suggest")).toHaveCount(0);
  await expect(page.getByText(/Suggest:/)).toHaveCount(0);

  await page.keyboard.press("ControlOrMeta+,");
  const names = await page.getByRole("navigation", { name: "Settings pages" }).getByRole("button").allTextContents();
  expect(names).not.toContain("Demo add-on");
});

async function draft(page: import("@playwright/test").Page) {
  await page.getByTestId("git-form-actions").getByRole("button", { name: "More commit message actions" }).click();
  await page.getByRole("menuitem", { name: "Demo: draft a commit message" }).click();
}

test("F1 an add-on prefills the commit message; typed text is never overwritten", async ({ page }) => {
  await page.goto("/?open=1&identity=1&addons=demo");
  await page.getByTestId("git-all-changes").click();
  const message = page.getByTestId("git-message");
  await expect(message).toHaveValue("");
  await draft(page);
  await expect(message).toHaveValue("feat: drafted by the demo add-on");

  // What the user typed stays: the draft is dropped, not merged in.
  await message.fill("my own words");
  await draft(page);
  await expect(message).toHaveValue("my own words");
  await message.fill("");
  await expect(message).toHaveValue("");
});

test("F1 without an add-on the commit form is not prefilled", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await page.getByTestId("git-all-changes").click();
  await expect(page.getByTestId("git-message")).toHaveValue("");
});

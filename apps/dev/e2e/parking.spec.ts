// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 2, gate point E-5: parked changes are listed (also those of a deleted branch), brought back
// and dropped (after a second click). E-4: the setting turns parking off and on. On the mock.

import { expect, test } from "@playwright/test";

test("E-5 parked changes listed, brought back, dropped", async ({ page }) => {
  await page.goto("/?open=1&parked=1");
  // The repository's actions lead to the list.
  await page.getByRole("button", { name: "More repository actions" }).click();
  await page.getByRole("menuitem", { name: /^Parked changes/ }).click();
  const view = page.locator('[data-testid="git-extension-view"][data-view="parking/list"]');
  await expect(view).toBeVisible();
  const rows = view.getByTestId("parked-row");
  await expect(rows).toHaveCount(2);

  // The branch deleted since is marked, and its changes are listed all the same.
  const old = rows.and(page.locator('[data-branch="old-experiment"]'));
  await expect(old.getByTestId("parked-orphaned")).toBeVisible();
  await expect(old).toContainText("/notes.md");
  await expect(rows.and(page.locator('[data-branch="feature/login"]')).getByTestId("parked-count")).toHaveText("2 files");

  // Bring back: gone from the list, and the answer says what happened.
  await rows.and(page.locator('[data-branch="feature/login"]')).getByTestId("parked-unpark").click();
  await expect(view.getByTestId("parked-message")).toContainText("Brought back 2 changes parked on feature/login");
  await expect(rows).toHaveCount(1);

  // Drop needs a second click and says that a snapshot keeps the changes.
  await old.getByTestId("parked-drop").click();
  await expect(view).toContainText("A snapshot keeps these changes");
  await old.getByTestId("parked-drop-confirm").click();
  await expect(rows).toHaveCount(0);
  await expect(view).toContainText("Nothing is parked");
});

test("E-4 the setting switches parking off and on", async ({ page }) => {
  await page.goto("/?open=1#settings/parking");
  const page_ = page.getByTestId("settings-page-parking");
  await expect(page_).toBeVisible();
  const on = page_.getByRole("checkbox", { name: "Park open changes when I switch branches" });
  await expect(on).toBeChecked();
  await on.uncheck();
  await expect(page_.getByRole("status")).toHaveText("Saved");
  await expect(on).not.toBeChecked();
  await on.check();
  await expect(on).toBeChecked();
});

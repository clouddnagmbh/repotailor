// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 2, gate point F-5 on the mock backend: a secret in an unpublished commit shows a hint above
// the changes; the wizard lists it masked, previews the rewrite and runs it; after that the hint is
// gone. A secret that a server has already is refused with the advice to revoke it.

import { expect, test } from "@playwright/test";

test("F-5 the hint, the preview and the rescue", async ({ page }) => {
  await page.goto("/?open=1&identity=1&secrets=1");
  await page.getByRole("button", { name: "All changes in the repository" }).click();
  const hint = page.locator('[data-testid="extension-git-hint"][data-view="changes"]');
  // The shell shows one hint at a time; the profile hint comes first and is dismissed once.
  await expect(hint).toContainText("Commits as Ada Lovelace");
  await hint.getByRole("button", { name: "Dismiss hint" }).click();
  await expect(hint).toContainText("A password, key or token is in commits you have not pushed.");
  await hint.getByRole("button", { name: "Review and remove…" }).click();
  const dialog = page.getByTestId("rescue-dialog");
  await expect(dialog.getByTestId("rescue-findings")).toContainText("config/app.yml:2 password");
  await expect(dialog.getByTestId("rescue-findings")).toContainText("password: ***");
  await expect(dialog.getByTestId("rescue-run")).toBeDisabled();
  await dialog.getByTestId("rescue-preview").click();
  await expect(dialog.getByTestId("rescue-plan-counts")).toContainText("2 commit(s) are rewritten on main");
  await expect(dialog.getByTestId("rescue-plan")).toContainText("refs/gittailor/backup/");
  await dialog.getByTestId("rescue-run").click();
  await expect(dialog.getByTestId("rescue-done")).toContainText("Removed a secret from 2 commit(s) on main");
  await dialog.getByTestId("rescue-close").click();
  await expect(hint).toHaveCount(0);
});

test("F-5 a published secret is refused with the advice to revoke it", async ({ page }) => {
  await page.goto("/?open=1&secrets=published");
  // A secret the server has is not what a push sends: no hint.
  await page.getByRole("button", { name: "All changes in the repository" }).click();
  await expect(page.locator('[data-testid="git-view"][data-kind="changes"]')).toBeVisible();
  await expect(page.getByText("in commits you have not pushed")).toHaveCount(0);
  // The history scan finds it all the same; the rescue is refused.
  await page.getByRole("button", { name: "More repository actions" }).click();
  await page.getByRole("menuitem", { name: "Find secrets in history…" }).click();
  const dialog = page.getByTestId("rescue-dialog");
  await expect(dialog.getByTestId("rescue-findings")).toContainText("config/app.yml:2 password");
  await dialog.getByTestId("rescue-preview").click();
  await expect(dialog.getByTestId("rescue-blocked")).toContainText("Revoke the secret");
  await expect(dialog.getByTestId("rescue-run")).toBeDisabled();
});

test("F-5 without a secret there is no hint", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await page.getByRole("button", { name: "All changes in the repository" }).click();
  await expect(page.locator('[data-testid="git-view"][data-kind="changes"]')).toBeVisible();
  await expect(page.getByText("in commits you have not pushed")).toHaveCount(0);
});

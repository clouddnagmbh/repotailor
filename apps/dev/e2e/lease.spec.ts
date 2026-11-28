// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, gate point B-6 on the mock backend: a branch rewritten after its push is refused by the
// normal push; the changes view offers "Force push with lease…" with its plan (the commits the
// server loses, the lease, the backup); the push goes through, ⌘/Ctrl+Z puts the server back.
// The settings page "Protected branches" sets the repository's patterns; a protected branch is
// never force pushed.

import { expect, test, type Page } from "@playwright/test";

const URL = "/?open=1&scenario=clean&identity=1&rewritten=1";

function hint(page: Page) {
  return page.getByTestId("repository-view").locator('[data-testid="extension-git-hint"]');
}

/** The hint about the rewritten branch (other hints come first and are dismissed). */
async function rewrittenHint(page: Page) {
  const h = hint(page);
  for (let i = 0; i < 5; i++) {
    await expect(h).toBeVisible();
    if ((await h.textContent())?.includes("You rewrote feature/login")) return h;
    await h.getByRole("button", { name: "Dismiss hint" }).click();
  }
  await expect(h).toContainText("You rewrote feature/login");
  return h;
}

test("B-6 a refused push of a rewritten branch offers force push with lease, with its plan and undo", async ({ page }) => {
  await page.goto(URL);
  // The normal push is refused: the branch and the server went apart.
  await expect(page.getByTestId("sync-cluster")).toHaveAttribute("data-state", "diverged");
  const h = await rewrittenHint(page);
  await expect(h).toContainText("a normal push is refused");
  await h.getByRole("button", { name: "Force push with lease…" }).click();

  const dialog = page.getByTestId("lease-dialog");
  await expect(dialog).toContainText("Replaces origin/feature/login with your feature/login");
  await expect(dialog.getByTestId("lease-overwritten")).toContainText("Add login");
  await expect(dialog.getByTestId("lease-overwritten")).not.toContainText("reviewed");
  await expect(dialog.getByTestId("lease-expect")).toContainText("the push is refused if origin/feature/login is anything else");
  await expect(dialog.getByTestId("lease-backup")).toContainText("refs/repotailor/backup/");
  await expect(dialog.getByTestId("lease-backup")).toContainText("remote-origin-feature/login");
  await dialog.getByTestId("lease-push").click();
  await expect(dialog.getByTestId("lease-done")).toContainText("Replaced origin/feature/login");
  await dialog.getByTestId("lease-close").click();

  await expect(page.getByTestId("sync-cluster")).not.toHaveAttribute("data-state", "diverged");
  await expect(page.getByText("You rewrote feature/login")).toHaveCount(0);

  // ⌘/Ctrl+Z puts the server back: the branch and the server are apart again.
  await page.getByTestId("repository-view").click({ position: { x: 5, y: 5 } });
  await page.keyboard.press("ControlOrMeta+z");
  await expect(page.getByTestId("undo-hint-text")).toContainText("Undid:");
  await expect(page.getByTestId("sync-cluster")).toHaveAttribute("data-state", "diverged");
});

test("B-6 the protected branches page; a protected branch is never force pushed", async ({ page }) => {
  await page.goto(`${URL}#settings/protected`);
  const settings = page.getByTestId("protected-page");
  await expect(settings.getByTestId("protected-source")).toContainText("Using the default: main, master and release/*");
  await settings.getByLabel("Patterns").fill("main\nfeature/*");
  await settings.getByTestId("protected-save").click();
  await expect(settings.getByRole("status")).toHaveText("Saved");
  await expect(settings.getByTestId("protected-source")).toContainText("This repository has its own list.");
  await page.getByRole("button", { name: "Done" }).click();

  const h = await rewrittenHint(page);
  await h.getByRole("button", { name: "Force push with lease…" }).click();
  const dialog = page.getByTestId("lease-dialog");
  await expect(dialog.getByTestId("lease-blocked")).toContainText("feature/login is protected (feature/*)");
  await expect(dialog.getByTestId("lease-push")).toBeDisabled();
  await dialog.getByRole("button", { name: "Cancel" }).click();

  // Back to the default, then nothing protected at all.
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByTestId("settings").getByRole("button", { name: "Protected branches" }).click();
  await page.getByTestId("protected-none").click();
  await expect(page.getByTestId("protected-source")).toContainText("Nothing is protected in this repository.");
  await page.getByTestId("protected-default").click();
  await expect(page.getByTestId("protected-source")).toContainText("Using the default");
});

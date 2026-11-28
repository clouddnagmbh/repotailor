// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 4, gate point B-5 on the mock backend: "Repository maintenance" shows the branches that
// can go (the demo's `feature/auth` is merged into `main`; `main` is kept), the large files and
// the health report; cleaning up previews first, deletes as one operation and ⌘/Ctrl+Z brings the
// branch back; a finding has its way out.

import { expect, test } from "@playwright/test";

async function openView(page: import("@playwright/test").Page) {
  await page.goto("/?open=1");
  await page.getByRole("button", { name: "More repository actions" }).click();
  await page.getByRole("menuitem", { name: /^Repository maintenance/ }).click();
  await expect(page.getByTestId("maint-branches")).toBeVisible();
}

test("B-5 branches that can go, what is kept, the preview shows what would happen", async ({ page }) => {
  await openView(page);
  const rows = page.getByTestId("maint-branch");
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toHaveAttribute("data-branch", "feature/auth");
  await expect(rows.first()).toContainText("merged into main");
  await expect(page.getByTestId("maint-kept")).toContainText("main (protected)");

  await expect(page.getByTestId("maint-preview")).toBeDisabled();
  await page.getByTestId("maint-pick").check();
  await page.getByTestId("maint-preview").click();
  const plan = page.getByTestId("maint-plan");
  await expect(plan.getByTestId("maint-plan-ref")).toHaveText("feature/auth is deleted");
  // A preview changes nothing.
  await expect(rows).toHaveCount(1);
  await plan.getByTestId("maint-cancel").click();
  await expect(plan).toHaveCount(0);
});

test("B-5 clean up as one operation, then ⌘/Ctrl+Z brings the branch back", async ({ page }) => {
  await openView(page);
  await page.getByTestId("maint-pick").check();
  await page.getByTestId("maint-preview").click();
  await page.getByTestId("maint-go").click();
  await expect(page.getByTestId("maint-notice")).toContainText("Deleted 1 branch");
  await expect(page.getByTestId("maint-branch")).toHaveCount(0);

  // The shortcuts are the app's when no field has the focus.
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press("ControlOrMeta+z");
  await expect(page.getByTestId("undo-hint-text")).toContainText("Undid:");
  // The view reads again when the repository reloads; the branch is a candidate once more.
  await expect(page.getByTestId("maint-branch")).toHaveCount(1);
});

test("B-5 large files and health with the way out", async ({ page }) => {
  await openView(page);
  const blobs = page.getByTestId("maint-blob");
  await expect(blobs).toHaveCount(3);
  await expect(blobs.first()).toContainText("/assets/intro.mp4");
  await expect(blobs.first()).toContainText("in HEAD");
  await expect(blobs.nth(2)).toContainText("LFS");

  const findings = page.getByTestId("maint-finding");
  await expect(findings).toHaveCount(2);
  await expect(page.getByTestId("maint-stats")).toContainText("loose objects");
  // Each finding has its way out, an action the app already has.
  await findings.filter({ hasText: "own history" }).getByTestId("maint-fix").click();
  await expect(page.getByTestId("maint-notice")).toContainText("time machine");
  await findings.filter({ hasText: "not on a branch" }).getByTestId("maint-fix").click();
  await expect(page.getByTestId("graph-row").first()).toBeVisible();
});

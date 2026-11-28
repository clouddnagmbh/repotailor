// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 1, gate point F-5 on the mock backend: a pull whose changes meet a local commit on the
// same line stops with a conflict, leads into the kit's conflict view, and the commit after
// choosing a side ends the merge. (Fast-forward and merge commit against a real remote:
// `cargo test -p gt-app --test sync`.)

import { expect, test } from "@playwright/test";

test("F-5 a pull with a conflict leads to the conflict view; the commit ends the merge", async ({ page }) => {
  await page.goto("/?open=1&identity=1&scenario=clean&incoming=conflict");
  await expect(page.getByTestId("git-panel")).toBeVisible();
  await page.getByTestId("git-sync-menu").click();
  await page.getByRole("menuitem", { name: "Pull" }).click();

  // The panel says the merge needs a decision and leads into the conflict view.
  const merging = page.getByTestId("git-merging");
  await expect(merging).toContainText("The merge needs your decision");
  await page.getByTestId("git-resolve").click();
  const file = page.getByTestId("merge-file");
  await expect(file).toHaveAttribute("data-path", "README.md");
  // The kit's conflict view of the file, line by line: mine and theirs side by side.
  await file.getByTestId("merge-by-line").click();
  await expect(page.getByTestId("text-merge")).toBeVisible();
  await expect(page.getByTestId("text-merge-block")).toHaveCount(1);
  await page.getByTestId("text-merge-theirs").click();
  await page.getByTestId("text-merge-resolve").click();

  // Every conflict is resolved: the commit finishes the merge.
  await expect(merging).toContainText("Commit to finish the merge");
  await page.getByTestId("git-message").fill("Merge origin/main");
  await page.getByTestId("git-commit").click();
  await expect(merging).toHaveCount(0);
  await expect(page.getByTestId("git-log-row").first()).toContainText("Merge origin/main");
});

test("F3 an add-on's note shows under a conflicted file; without add-ons there is none", async ({ page }) => {
  for (const addons of [false, true]) {
    await page.goto(`/?open=1&identity=1&scenario=clean&incoming=conflict${addons ? "&addons=demo" : ""}`);
    await expect(page.getByTestId("git-panel")).toBeVisible();
    await page.getByTestId("git-sync-menu").click();
    await page.getByRole("menuitem", { name: "Pull" }).click();
    await page.getByTestId("git-resolve").click();
    const file = page.getByTestId("merge-file");
    await expect(file).toBeVisible();
    if (!addons) {
      await expect(page.getByTestId("conflict-banner")).toHaveCount(0);
      continue;
    }
    const note = file.getByTestId("conflict-banner");
    await expect(note).toContainText("Demo note about");
    await note.getByTestId("conflict-banner-action").click();
    await expect(page.getByText("Demo acknowledged")).toBeVisible();
  }
});

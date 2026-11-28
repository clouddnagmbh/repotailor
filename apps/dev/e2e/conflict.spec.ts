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

  // Wave 8: the conflict view opens by itself (no "Resolve conflicts" click) and shows the first file.
  const file = page.getByTestId("merge-file");
  await expect(file).toHaveAttribute("data-path", "README.md");
  await expect(page.getByTestId("text-merge")).toBeVisible();
  await expect(page.getByTestId("text-merge-block")).toHaveCount(1);
  await page.getByTestId("text-merge-theirs").click();
  // The key resolves the last file and carries on: the merge commit, with Git's message.
  await page.keyboard.press(`${process.platform === "darwin" ? "Meta" : "Control"}+Enter`);
  await expect(page.getByTestId("merge-files")).toHaveCount(0);
  await expect(page.getByTestId("git-log-row").first()).toContainText("Merge");
});

test("F3 an add-on's note shows under a conflicted file; without add-ons there is none", async ({ page }) => {
  for (const addons of [false, true]) {
    await page.goto(`/?open=1&identity=1&scenario=clean&incoming=conflict${addons ? "&addons=demo" : ""}`);
    await expect(page.getByTestId("git-panel")).toBeVisible();
    await page.getByTestId("git-sync-menu").click();
    await page.getByRole("menuitem", { name: "Pull" }).click();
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

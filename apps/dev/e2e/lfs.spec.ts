// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, gate point E-6: Git LFS on the mock (its demo tracks `*.psd` and `*.mov`; with
// `?lfs=missing` two of its three LFS files are only pointers). The panel says how many are
// missing, the LFS view lists them with "Download", the status bar shows the transfer, and
// track and untrack change the patterns (the core's undo is proven in `cargo test --test lfs`).

import { expect, test } from "@playwright/test";

const view = '[data-testid="git-extension-view"][data-view="lfs/files"]';

test("E-6 LFS view, download, track and untrack, progress in the status bar", async ({ page }) => {
  await page.goto("/?open=1&lfs=missing");
  const hint = page.locator('[data-testid="extension-action"][data-action="lfs/missing"]');
  await expect(hint).toHaveText("2 LFS files not downloaded");
  await hint.click();
  const lfs = page.locator(view);
  await expect(lfs).toBeVisible();

  // Files and missing objects.
  const files = lfs.getByTestId("lfs-file");
  await expect(files).toHaveCount(3);
  await expect(lfs.getByTestId("lfs-missing")).toContainText("2 files are only a pointer here");
  const intro = files.and(page.locator('[data-path="/media/intro.mov"]'));
  await expect(intro).toHaveAttribute("data-here", "false");
  await expect(intro).toContainText("Missing");
  await expect(files.and(page.locator('[data-path="/design/logo.psd"]'))).toContainText("Downloaded");
  await expect(lfs.getByTestId("lfs-endpoint")).toHaveText("https://git.example.com/team/demo.git/info/lfs");

  // Download one: the status bar shows the progress, then the file is here.
  await intro.getByTestId("lfs-download").click();
  const status = page.getByTestId("lfs-status");
  await expect(status).toContainText(/Downloading 1 LFS file \(.* of 46 MB\)/);
  await expect(intro).toHaveAttribute("data-here", "true");
  await expect(status).toHaveCount(0);
  await expect(hint).toHaveText("1 LFS file not downloaded");

  // Download the rest.
  await lfs.getByTestId("lfs-download-all").click();
  await expect(status).toBeVisible();
  await expect(lfs.getByTestId("lfs-missing")).toHaveCount(0);
  await expect(files.and(page.locator('[data-here="false"]'))).toHaveCount(0);
  await expect(hint).toHaveCount(0);

  // Track and untrack.
  const patterns = lfs.getByTestId("lfs-pattern");
  await expect(patterns).toHaveCount(2);
  await lfs.getByTestId("lfs-pattern-input").fill("my file.bin");
  await lfs.getByTestId("lfs-track").click();
  await expect(patterns).toHaveCount(3);
  await expect(patterns.nth(2)).toHaveAttribute("data-pattern", "my[[:space:]]file.bin");
  await expect(lfs.getByTestId("lfs-pattern-input")).toHaveValue("");
  // Tracking twice is refused in plain words.
  await lfs.getByTestId("lfs-pattern-input").fill("*.psd");
  await lfs.getByTestId("lfs-track").click();
  await expect(lfs.getByTestId("lfs-error")).toHaveText("*.psd is already tracked by LFS.");
  await patterns.nth(2).getByTestId("lfs-untrack").click();
  await expect(patterns).toHaveCount(2);
  await patterns.and(page.locator('[data-pattern="*.mov"]')).getByTestId("lfs-untrack").click();
  await expect(patterns).toHaveCount(1);
  await expect(patterns.first()).toHaveAttribute("data-pattern", "*.psd");
});

test("E-6 without missing files: LFS in the More menu, no hint", async ({ page }) => {
  await page.goto("/?open=1");
  await expect(page.locator('[data-testid="extension-action"][data-action="lfs/missing"]')).toHaveCount(0);
  await page.getByRole("button", { name: "More repository actions" }).click();
  await page.getByRole("menuitem", { name: "Git LFS" }).click();
  const lfs = page.locator(view);
  await expect(lfs.getByTestId("lfs-file")).toHaveCount(3);
  await expect(lfs.getByTestId("lfs-missing")).toHaveCount(0);
  await expect(lfs.getByTestId("lfs-download-all")).toHaveCount(0);
});

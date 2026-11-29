// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 7, gate point E-2 on the mock backend: a pull that stops on a conflicted lockfile offers
// "Regenerate lockfile…" in the conflict view; the dialog shows the command before anything runs,
// the output after, and a failing command leaves the file conflicted. (The real thing against npm
// and cargo, with undo byte for byte: `cargo test -p rpt-app --test lockfile`.)

import { expect, test, type Page } from "@playwright/test";

import { pullIntoConflict } from "./support/sync";

async function intoConflict(page: Page, query: string) {
  await page.goto(`/?open=1&identity=1&scenario=clean&${query}`);
  await expect(page.getByTestId("sync-cluster")).toBeVisible();
  await pullIntoConflict(page);
  const file = page.getByTestId("merge-file");
  await expect(file).toHaveAttribute("data-path", "package-lock.json");
  await file.getByTestId("merge-by-line").click();
  await expect(page.getByTestId("text-merge")).toBeVisible();
}

test("E-2 the conflict view offers to regenerate the lockfile and shows the command first", async ({ page }) => {
  await intoConflict(page, "lockfile=conflict");
  await page.getByRole("button", { name: "Regenerate lockfile…" }).click();
  const dialog = page.getByTestId("lockfile-dialog");
  await expect(page.getByTestId("lockfile-command")).toHaveText("npm install --package-lock-only --ignore-scripts");
  await expect(page.getByTestId("lockfile-cwd")).toHaveText("/");
  // Nothing has run and nothing is staged yet: the output panel is not there.
  await expect(page.getByTestId("lockfile-output")).toHaveCount(0);
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(dialog).toHaveCount(0);
  await page.getByRole("button", { name: "Regenerate lockfile…" }).click();
  await page.getByTestId("lockfile-run").click();
  await expect(page.getByTestId("lockfile-output")).toContainText("Regenerated package-lock.json");
  await expect(page.getByTestId("lockfile-output")).toContainText("added 2 packages");
  await page.getByTestId("lockfile-close").click();
  await expect(dialog).toHaveCount(0);
  // The file is resolved: the merge only needs its commit.
  await expect(page.getByTestId("merge-files-done")).toBeVisible();
});

test("E-2 the output of the command shows while it runs, before the result", async ({ page }) => {
  await intoConflict(page, "lockfile=conflict");
  await page.getByRole("button", { name: "Regenerate lockfile…" }).click();
  await page.getByTestId("lockfile-run").click();
  const live = page.getByTestId("lockfile-live");
  await expect(page.getByTestId("lockfile-running")).toContainText("npm install --package-lock-only");
  await expect(live).toContainText("npm info using npm");
  // The result is not there yet: the last line has not been printed.
  await expect(live).not.toContainText("added 2 packages");
  await expect(page.getByTestId("lockfile-output")).toHaveCount(0);
  await expect(page.getByTestId("lockfile-output")).toContainText("Regenerated package-lock.json");
  await expect(page.getByTestId("lockfile-live")).toHaveCount(0);
});

test("E-2 a failing command shows its output and leaves the conflict", async ({ page }) => {
  await intoConflict(page, "lockfile=fail");
  await page.getByRole("button", { name: "Regenerate lockfile…" }).click();
  await page.getByTestId("lockfile-run").click();
  const dialog = page.getByTestId("lockfile-dialog");
  const out = page.getByTestId("lockfile-output");
  await expect(out).toContainText("exit code 1");
  await expect(out).toContainText("The file is as it was");
  await expect(out).toContainText("E404");
  // It can be tried again, or given up.
  await expect(page.getByTestId("lockfile-run")).toHaveText(/Run again/);
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByTestId("text-merge")).toBeVisible();
  await expect(page.getByTestId("merge-files")).toBeVisible();
});

test("E-2 no lockfile, no action", async ({ page }) => {
  await page.goto("/?open=1&identity=1&scenario=clean&incoming=conflict");
  await pullIntoConflict(page);
  await page.getByTestId("merge-file").getByTestId("merge-by-line").click();
  await expect(page.getByTestId("text-merge")).toBeVisible();
  await expect(page.getByRole("button", { name: "Regenerate lockfile…" })).toHaveCount(0);
});

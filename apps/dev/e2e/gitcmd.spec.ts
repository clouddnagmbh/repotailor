// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 4, strand A, gate point A-7 on the mock backend: "Paste Git command…" and a line `git …`
// in the quick switcher show the explanation, the plan (for rewriting commands the dry run) with
// its Git command line, run the command as one operation, and ⌘/Ctrl+Z takes it back. What
// RepoTailor does not run explains itself and offers "Copy".

import { expect, test, type Page } from "@playwright/test";

const mod = process.platform === "darwin" ? "Meta" : "Control";

async function openDialog(page: Page) {
  await page.getByRole("button", { name: "More repository actions" }).click();
  await page.getByRole("menuitem", { name: "Paste Git command…" }).click();
  const dialog = page.getByTestId("gitcmd-dialog");
  await expect(dialog).toBeVisible();
  return dialog;
}

test("A-7 paste a Git command: explanation, plan, run, then ⌘/Ctrl+Z", async ({ page }) => {
  await page.goto("/?open=1");
  const branch = page.getByTestId("branch-button");
  const before = (await branch.textContent())?.trim() ?? "";
  const dialog = await openDialog(page);
  await dialog.getByTestId("gitcmd-input").fill("git switch -c topic");

  const cmd = dialog.getByTestId("gitcmd-command");
  await expect(cmd).toHaveCount(1);
  await expect(cmd.getByTestId("gitcmd-summary")).toContainText("Creates the branch topic");
  await expect(cmd.getByTestId("gitcmd-flags")).toContainText("Creates a new branch with this name first");
  await expect(cmd.getByTestId("gitcmd-plan-command")).toHaveText("git switch -c topic");
  await dialog.getByTestId("gitcmd-run").click();
  await expect(cmd.getByTestId("gitcmd-done")).toBeVisible();
  await expect(dialog.getByTestId("gitcmd-undo-hint")).toBeVisible();
  await dialog.getByTestId("gitcmd-close").click();
  await expect(page.getByTestId("gitcmd-dialog")).toHaveCount(0);
  await expect(branch).toContainText("topic");

  await page.getByTestId("repository-view").click({ position: { x: 5, y: 5 } });
  await page.keyboard.press("ControlOrMeta+z");
  await expect(page.getByTestId("undo-hint-text")).toContainText("Undid:");
  await expect(branch).toHaveText(before);
});

test("A-7 several commands run one at a time; a rewriting one shows its dry run first", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  const dialog = await openDialog(page);
  await dialog.getByTestId("gitcmd-input").fill("git tag t1 && git reset --hard HEAD~1");
  const cmds = dialog.getByTestId("gitcmd-command");
  await expect(cmds).toHaveCount(2);
  await expect(cmds.nth(0).getByTestId("gitcmd-plan-command")).toHaveText("git tag t1");
  await expect(cmds.nth(1)).toContainText("Planned once the command before it has run.");
  await dialog.getByTestId("gitcmd-run").click();
  await expect(cmds.nth(0).getByTestId("gitcmd-done")).toBeVisible();
  // The reset is next: its plan is a dry run, nothing has changed yet.
  await expect(cmds.nth(1).getByTestId("gitcmd-plan")).toContainText("Dry run (nothing has changed yet)");
  await expect(cmds.nth(1).getByTestId("gitcmd-flags")).toContainText("uncommitted changes are thrown away");
  await expect(cmds.nth(1).getByTestId("gitcmd-plan-command")).toHaveText("git reset --hard HEAD~1");
  await dialog.getByTestId("gitcmd-close").click();
});

test("A-7 what RepoTailor does not run says why and offers Copy", async ({ page }) => {
  await page.goto("/?open=1");
  const dialog = await openDialog(page);
  const input = dialog.getByTestId("gitcmd-input");
  await input.fill("git log | head\ngit push --force\ngit -C ../other status\nls -la");
  const cmds = dialog.getByTestId("gitcmd-command");
  await expect(cmds).toHaveCount(4);
  await expect(cmds.nth(0).getByTestId("gitcmd-reason")).toContainText("Pipes (|) are not run");
  await expect(cmds.nth(1).getByTestId("gitcmd-reason")).toContainText("--force-with-lease");
  await expect(cmds.nth(2).getByTestId("gitcmd-reason")).toContainText("-C");
  await expect(cmds.nth(3).getByTestId("gitcmd-reason")).toContainText("Only git commands");
  await expect(dialog.getByTestId("gitcmd-run")).toBeDisabled();
  await cmds.nth(1).getByTestId("gitcmd-copy").click();
  await expect(cmds.nth(1)).toContainText(/Copied|Select the text to copy/);
});

test("A-7 a line `git …` in the quick switcher opens it with that line", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await expect(page.getByTestId("repository-view")).toBeVisible();
  await page.keyboard.press(`${mod}+p`);
  await page.keyboard.type("git branch from-palette");
  const option = page.getByTestId("switcher-option");
  await expect(option).toHaveCount(1);
  await expect(option).toContainText("Run “git branch from-palette”…");
  await page.keyboard.press("Enter");
  const dialog = page.getByTestId("gitcmd-dialog");
  await expect(dialog.getByTestId("gitcmd-input")).toHaveValue("git branch from-palette");
  await expect(dialog.getByTestId("gitcmd-summary")).toContainText("Creates the branch from-palette");
  await expect(dialog.getByTestId("gitcmd-plan-command")).toHaveText("git branch from-palette");
});

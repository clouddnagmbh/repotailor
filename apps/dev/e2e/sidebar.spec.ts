// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 1, strand C, gate points C-1 and C-2 on the mock backend: the summary at each tab and the
// sidebar with branches, remotes, tags, stashes and worktrees. (That the numbers equal `git status`
// and `git worktree list` is decided by `cargo test -p rpt-app --test workspace`.)

import { expect, test, type Page } from "@playwright/test";

const tabs = (page: Page) => page.getByRole("tablist", { name: "Repositories" }).getByRole("tab");

test("every tab shows branch, ahead/behind and number of changes", async ({ page }) => {
  await page.goto("/?open=2&summary=1:0:3:7");
  const summaries = page.getByTestId("tab-summary");
  await expect(summaries).toHaveCount(2);
  await expect(summaries.nth(0)).toHaveText("main ↓3 ●7");
  await expect(summaries.nth(0)).toHaveAttribute("aria-label", "Branch main, 3 to pull, 7 changes");
  // The second repository shows what the mock Git says: two commits to push, three changes.
  await expect(summaries.nth(1)).toHaveText("main ↑2 ●3");
  await expect(tabs(page).nth(1)).toHaveAccessibleDescription("Branch main, 2 to push, 3 changes");
});

test("a long tab name gives way; the summary stays on one line", async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 700 });
  await page.goto("/?open=3&summary=1:0:3:7");
  const summaries = page.getByTestId("tab-summary");
  await expect(summaries).toHaveCount(3);
  const line = await summaries.nth(0).evaluate((e) => parseFloat(getComputedStyle(e).lineHeight) || 20);
  for (const s of await summaries.all()) {
    const box = (await s.boundingBox())!;
    expect(box.height).toBeLessThan(line * 1.5);
  }
});

test("a failed background fetch is a quiet sign at the tab, not a dialog", async ({ page }) => {
  await page.goto("/?open=2&fetchIssue=1");
  const sign = page.getByTestId("tab-fetch-issue");
  await expect(sign).toHaveCount(1);
  await expect(sign).toHaveAttribute("title", /could not resolve host/);
  await expect(page.getByRole("alert")).toHaveCount(0);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByTestId("tab-fetch-issue")).toHaveText("!");
});

test("the sidebar lists branches, remotes, tags, stashes and worktrees", async ({ page }) => {
  await page.goto("/?open=2");
  const sidebar = page.getByRole("navigation", { name: "Repository" });
  const items = (name: string) => sidebar.getByRole("region", { name }).getByTestId("sidebar-item");
  await expect(items("Branches").filter({ hasText: "main" }).first()).toHaveClass(/current/);
  // Remote branches sit under their remote in the tree, not among the local branches.
  await expect(sidebar.getByRole("region", { name: "Remotes" })).toContainText("origin");
  await expect(sidebar.locator('[data-ref="refs/remotes/origin/main"]')).toHaveCount(1);
  // Tags start folded; one click opens them.
  await sidebar.getByRole("region", { name: "Tags" }).getByRole("button", { expanded: false }).first().click();
  await expect(items("Tags").filter({ hasText: "v1.0" })).toHaveCount(1);
  // The mock scenario has no stash: the tree shows no empty section.
  await expect(sidebar.getByRole("region", { name: "Stashes" })).toHaveCount(0);
  const worktrees = items("Worktrees");
  await expect(worktrees).toHaveCount(3);
  await expect(worktrees.nth(0)).toContainText("webshop");
  await expect(worktrees.nth(0)).toContainText("main");
  await expect(worktrees.nth(1)).toContainText("review/pr-12");
  await expect(worktrees.nth(2)).toContainText("locked");
  await expect(worktrees.nth(2)).toContainText("missing");
  await expect(worktrees.nth(2).getByRole("button")).toBeDisabled();
});

test("a worktree opens as its own tab", async ({ page }) => {
  await page.goto("/?open=2");
  const sidebar = page.getByRole("navigation", { name: "Repository" });
  await sidebar.getByRole("region", { name: "Worktrees" }).getByRole("button", { name: /webshop-review/ }).click();
  await expect(tabs(page)).toHaveCount(3);
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("webshop-review");
});

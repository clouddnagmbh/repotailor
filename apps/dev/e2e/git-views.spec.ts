// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 0, gate point G-10: the Git views on the mock backend (the kit's in-memory repository, the
// `showcase` scenario): graph, changes with a diff, file tree with a file, blame. Read-only.

import { expect, test, type Page } from "@playwright/test";

const view = (page: Page, kind: string) => page.locator(`[data-testid="git-view"][data-kind="${kind}"]`);

test("opening a repository shows its Git panel in the sidebar", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Open repository" }).first().click();
  const sidebar = page.getByRole("navigation", { name: "Repository" });
  await expect(sidebar).toContainText("gittailor");
  await expect(sidebar.getByTestId("git-all-changes")).toBeVisible();
  await expect(sidebar.getByTestId("git-tool-graph")).toBeVisible();
});

test("the graph shows the commits of the repository with its branches", async ({ page }) => {
  await page.goto("/?open=1");
  await page.getByTestId("git-tool-graph").click();
  await expect(view(page, "graph")).toBeVisible();
  const summaries = page.getByTestId("graph-summary");
  await expect(summaries.filter({ hasText: "Initial commit" })).toHaveCount(1);
  await expect(summaries.filter({ hasText: "Rewrite the app" })).toHaveCount(1);
  expect(await page.getByTestId("graph-row").count()).toBeGreaterThan(3);
});

test("the changes view lists the working tree changes and shows the diff of one", async ({ page }) => {
  await page.goto("/?open=1");
  await page.getByTestId("git-all-changes").click();
  await expect(view(page, "changes")).toBeVisible();
  const rows = page.getByTestId("changes-row");
  await expect(rows).toHaveCount(3);
  await expect(rows.and(page.locator('[data-path="/README.md"]'))).toHaveAttribute("data-state", "modified");
  await expect(rows.and(page.locator('[data-path="/src/new.txt"]'))).toHaveAttribute("data-state", "untracked");
  await expect(rows.and(page.locator('[data-path="/docs/blocked.txt"]'))).toHaveAttribute("data-state", "deleted");
  await rows.and(page.locator('[data-path="/README.md"]')).click();
  await expect(page.getByTestId("changes-detail")).toContainText("(edited here)");
});

test("the file tree lists the files and opens one", async ({ page }) => {
  await page.goto("/?open=1");
  await page.getByTestId("git-tool-gt-files").click();
  await expect(view(page, "file")).toBeVisible();
  const entry = (path: string) => page.locator(`[data-testid="tree-entry"][data-path="${path}"]`);
  await expect(entry("/src")).toBeVisible();
  await expect(entry("/README.md")).toBeVisible();
  await entry("/src").click();
  await entry("/src/app.txt").click();
  await expect(entry("/src/app.txt")).toHaveAttribute("aria-selected", "true");
  await expect(page.getByTestId("file-main")).toContainText("app v3");
});

test("blame of a file shows its lines with the commits that changed them", async ({ page }) => {
  await page.goto("/?open=1");
  await page.getByTestId("git-tool-gt-files").click();
  await page.locator('[data-testid="tree-entry"][data-path="/src"]').click();
  await page.locator('[data-testid="tree-entry"][data-path="/src/app.txt"]').click();
  await page.getByRole("button", { name: "Blame" }).click();
  await expect(page.getByTestId("blame-view")).toHaveAttribute("data-path", "/src/app.txt");
  await expect(page.getByTestId("blame-line")).toHaveCount(1);
  await expect(page.getByTestId("blame-commit").first()).toContainText("Rewrite the app");
});

test("switching tabs closes the open Git view", async ({ page }) => {
  await page.goto("/?open=2");
  await page.getByTestId("git-all-changes").click();
  await expect(view(page, "changes")).toBeVisible();
  await page.getByRole("tab", { name: "gittailor" }).click();
  await expect(page.getByTestId("git-view")).toHaveCount(0);
});

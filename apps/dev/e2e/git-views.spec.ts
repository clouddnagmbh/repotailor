// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 0, gate point G-10: the Git views on the mock backend (the kit's in-memory repository, the
// `showcase` scenario): graph, changes with a diff, file tree with a file, blame. Read-only.

import { expect, test, type Page } from "@playwright/test";

const view = (page: Page, kind: string) => page.locator(`[data-testid="git-view"][data-kind="${kind}"]`);

const entry = (page: Page, path: string) => page.locator(`[data-testid="tree-entry"][data-path="${path}"]`);

test("opening a repository shows its Git panel in the sidebar", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Open repository" }).first().click();
  const sidebar = page.getByRole("navigation", { name: "Repository" });
  await expect(page.getByRole("tab", { name: /gittailor/ })).toBeVisible();
  await expect(sidebar.getByTestId("place-changes")).toBeVisible();
  await expect(sidebar.getByTestId("place-history")).toBeVisible();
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
  // Wave 8: the changes are the default of the main area, no view to open.
  await expect(page.getByTestId("changes-workspace")).toBeVisible();
  const rows = page.getByTestId("changes-row");
  await expect(rows).toHaveCount(3);
  await expect(rows.and(page.locator('[data-path="/README.md"]'))).toHaveAttribute("data-state", "modified");
  await expect(rows.and(page.locator('[data-path="/src/new.txt"]'))).toHaveAttribute("data-state", "untracked");
  await expect(rows.and(page.locator('[data-path="/docs/blocked.txt"]'))).toHaveAttribute("data-state", "deleted");
  await rows.and(page.locator('[data-path="/README.md"]')).click();
  await expect(page.getByTestId("inline-diff")).toContainText("(edited here)");
});

test("the file tree lists the files and opens one", async ({ page }) => {
  await page.goto("/?open=1");
  await page.getByTestId("git-tool-gt-files").click();
  await expect(view(page, "file")).toBeVisible();
  await expect(entry(page, "/docs")).toHaveAttribute("data-kind", "dir");
  await expect(entry(page, "/src")).toHaveAttribute("data-kind", "dir");
  await entry(page, "/src").click();
  await expect(entry(page, "/src/new.txt")).toHaveAttribute("data-state", "untracked");
  await entry(page, "/README.md").click();
  await expect(entry(page, "/README.md")).toHaveAttribute("aria-selected", "true");
  await expect(page.getByTestId("file-main")).toContainText("A small project with a longer description.");
  await expect(page.getByTestId("file-main")).toContainText("(edited here)");
});

test("blame of a file shows its lines with the commits that changed them", async ({ page }) => {
  await page.goto("/?open=1");
  await page.getByTestId("git-tool-gt-files").click();
  await entry(page, "/README.md").click();
  await page.getByTestId("repository-view").getByRole("button", { name: "Blame" }).click();
  await expect(page.getByTestId("blame-view")).toHaveAttribute("data-path", "/README.md");
  await expect(page.getByTestId("blame-line")).toHaveCount(3);
  // The title line is from the first commit, the description from a later one.
  await expect(page.getByTestId("blame-commit")).toHaveText(["Initial commit", "Describe the project better"]);
});

test("the kit's file history opens from the file menu", async ({ page }) => {
  await page.goto("/?open=1");
  await page.getByTestId("git-tool-gt-files").click();
  await entry(page, "/README.md").click();
  await page.getByTestId("file-extension-actions").getByRole("button", { name: "More file actions" }).click();
  await page.getByRole("menuitem", { name: "File history" }).click();
  await expect(view(page, "file-history")).toBeVisible();
});

test("switching tabs closes the open Git view", async ({ page }) => {
  await page.goto("/?open=2");
  await page.getByTestId("git-tool-graph").click();
  await expect(view(page, "graph")).toBeVisible();
  await page.getByRole("tab", { name: "gittailor" }).click();
  // The opened view belongs to its tab; the other repository shows its default view.
  await expect(page.getByTestId("default-view")).toBeVisible();
});

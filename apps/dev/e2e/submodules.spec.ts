// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 3, gate point D-4 on the mock backend: the sidebar lists the submodules with their state
// (nested ones too), a submodule opens as a tab of its own with status, graph and commit like any
// repository, and the parent, which shows "new commits", commits the new pointer. (That the
// states and the pointer commit equal Git is decided by `cargo test -p gt-app --test submodules`.)

import { expect, test, type Page } from "@playwright/test";

const tabs = (page: Page) => page.getByRole("tablist", { name: "Repositories" }).getByRole("tab");
const row = (page: Page, path: string) => page.locator(`[data-testid="submodule-row"][data-path="${path}"]`);

test("D-4 submodules in the sidebar, open one as a tab, commit the new pointer", async ({ page }) => {
  await page.goto("/?open=1&identity=1&submodules=1");
  const section = page.getByTestId("sidebar-submodules");
  await expect(section).toBeVisible();
  await expect(row(page, "/kit").getByTestId("submodule-state")).toHaveText("new commits");
  await expect(row(page, "/kit/vendor/deep").getByTestId("submodule-state")).toHaveText("not initialized");

  // Open as a tab of its own: status, graph and commit form like any repository.
  await row(page, "/kit").getByRole("button", { name: /^kit/ }).click();
  await expect(tabs(page)).toHaveCount(2);
  await expect(tabs(page).nth(1)).toHaveText(/kit/);
  await expect(tabs(page).nth(1)).toHaveAttribute("aria-selected", "true");
  const sidebar = page.getByRole("navigation", { name: "Repository" });
  await expect(sidebar.locator("header").first()).toContainText("~/src/gittailor/kit");
  await expect(page.getByTestId("git-message")).toBeVisible();
  await page.getByTestId("git-tool-graph").click();
  await expect(page.locator('[data-testid="git-view"][data-kind="graph"]')).toBeVisible();
  expect(await page.getByTestId("graph-row").count()).toBeGreaterThan(0);

  // Back in the parent: commit the new pointer.
  await tabs(page).nth(0).click();
  await row(page, "/kit").getByTestId("submodule-commit").click();
  await expect(section.getByTestId("submodule-notice")).toContainText("Update the submodule kit");
  await expect(row(page, "/kit").getByTestId("submodule-state")).toHaveText("up to date");
  await expect(row(page, "/kit").getByTestId("submodule-commit")).toHaveCount(0);

  // The nested one is initialized from the same section.
  await row(page, "/kit/vendor/deep").getByTestId("submodule-init").click();
  await expect(row(page, "/kit/vendor/deep").getByTestId("submodule-state")).toHaveText("up to date");
});

test("D the view Submodules and worktrees sets a sparse checkout", async ({ page }) => {
  await page.goto("/?open=1&submodules=1");
  await page.getByRole("button", { name: "More repository actions" }).click();
  await page.getByRole("menuitem", { name: "Submodules and worktrees…" }).click();
  const view = page.getByTestId("submodules-view");
  await expect(view).toBeVisible();
  await expect(view.getByTestId("manage-submodule")).toHaveCount(2);
  await expect(view).toContainText("All files are checked out.");
  await view.getByLabel("Folders, one per line").fill("apps/ui\ncrates");
  await view.getByRole("button", { name: "Check out only these folders" }).click();
  await expect(view.getByTestId("manage-notice")).toHaveText("Check out only apps/ui, crates");
  await expect(view).toContainText("Only these folders");
  await view.getByRole("button", { name: "Check out all files" }).click();
  await expect(view.getByTestId("manage-notice")).toHaveText("Check out all files");
});

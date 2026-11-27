// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 3, gate point C-6 on the mock backend: the stack view (bottom to top, "needs a restack"),
// restack with a preview first, a branch on top of the stack, push the stack, the PR chain, and
// Git-Flow. The mock's demo stack: `feature/api` (amended, the server has another commit),
// `feature/ui` and `feature/docs` above it, both needing a restack.

import { expect, test } from "@playwright/test";

async function openView(page: import("@playwright/test").Page) {
  await page.goto("/?open=1");
  await page.getByRole("button", { name: "More repository actions" }).click();
  await page.getByRole("menuitem", { name: /^Stacked branches/ }).click();
  await expect(page.getByTestId("stack")).toBeVisible();
}

test("C-6 the stack from the top down, what needs a restack, restack after a preview", async ({ page }) => {
  await openView(page);
  const rows = page.getByTestId("stack-branch");
  await expect(rows).toHaveCount(3);
  // The top of the stack first.
  await expect(rows.nth(0)).toHaveAttribute("data-branch", "feature/docs");
  await expect(rows.nth(2)).toHaveAttribute("data-branch", "feature/api");
  await expect(page.getByTestId("needs-restack")).toHaveCount(2);

  await page.getByTestId("stack-restack").click();
  const plan = page.getByTestId("restack-plan");
  await expect(plan).toBeVisible();
  await expect(plan.getByTestId("restack-ref")).toHaveCount(2);
  await plan.getByTestId("restack-go").click();
  await expect(page.getByTestId("stacks-notice")).toContainText("Restacked 2 branches");
  await expect(page.getByTestId("needs-restack")).toHaveCount(0);
  await expect(page.getByTestId("stack-restack")).toHaveCount(0);
});

test("C-6 push the stack, then the chain of pull requests", async ({ page }) => {
  await openView(page);
  await page.getByTestId("stack-push").click();
  await expect(page.getByTestId("stacks-notice")).toContainText("Pushed");
  await expect(page.getByTestId("stack-push")).toBeDisabled();
  await page.getByTestId("stack-prs").click();
  const items = page.getByTestId("pr-chain-item");
  await expect(items).toHaveCount(3);
  await expect(items.nth(1)).toContainText("into feature/api");
  await expect(items.nth(0)).toContainText("into main");
});

test("C-6 a new branch on top of the stack", async ({ page }) => {
  await openView(page);
  await page.getByTestId("stack-new-name").fill("feature/extra");
  await page.getByTestId("stack-new-parent").selectOption("feature/docs");
  await page.getByTestId("stack-new").click();
  await expect(page.getByTestId("stack-branch")).toHaveCount(4);
  await expect(page.getByTestId("stack-branch").first()).toHaveAttribute("data-branch", "feature/extra");
});

test("C-6 Git-Flow: set up, start and finish", async ({ page }) => {
  await openView(page);
  await page.getByTestId("flow-init").click();
  await expect(page.getByTestId("flow-config")).toContainText("develop");
  await page.getByTestId("flow-name").fill("login");
  await page.getByTestId("flow-start").click();
  await expect(page.getByTestId("stacks-notice")).toContainText("Start feature login");
  await page.getByTestId("flow-finish").click();
  await expect(page.getByTestId("stacks-notice")).toContainText("Finish feature login");
});

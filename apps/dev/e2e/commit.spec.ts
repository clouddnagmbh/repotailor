// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 1, gate point F-2 on the mock backend: the commit form's helpers next to the message. The
// template of `commit.template` starts the message, the Conventional Commit help writes type,
// scope and breaking change into it, and "Change last commit" runs the kit's amend wizard (plan,
// backup ref, undo); since wave 8 the amend is the "Amend" box of the commit box.

import { expect, test, type Page } from "@playwright/test";

const message = (page: Page) => page.getByTestId("git-message");

async function formAction(page: Page, name: string) {
  await page.getByTestId("git-form-actions").getByRole("button", { name: "More commit message actions" }).click();
  await page.getByRole("menuitem", { name }).click();
}

test("F-2 the commit template starts the message, without Git's comment lines", async ({ page }) => {
  await page.goto("/?open=1&identity=1&template=1");
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await formAction(page, "Use commit template");
  await expect(message(page)).toHaveValue("Subject in a few words\n\nWhy:");
});

test("F-2 without a template there is no template action", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await page.getByTestId("git-form-actions").getByRole("button", { name: "More commit message actions" }).click();
  await expect(page.getByRole("menuitem", { name: "Conventional commit…" })).toBeVisible();
  await expect(page.getByRole("menuitem", { name: "Use commit template" })).toHaveCount(0);
});

test("F-2 the Conventional Commit help writes type, scope and breaking change, then the commit is made", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await message(page).fill("add the login\n\nWith a form.");
  await formAction(page, "Conventional commit…");
  const dialog = page.getByTestId("conventional-commit");
  await expect(dialog.getByLabel("Description")).toHaveValue("add the login");
  await dialog.getByLabel("Type").selectOption("feat");
  await dialog.getByLabel("Scope (optional)").fill("auth");
  await dialog.getByLabel("Breaking change").check();
  await dialog.getByLabel("What breaks (optional)").fill("the old session cookie is gone");
  await expect(page.getByTestId("cc-preview")).toHaveText("feat(auth)!: add the login\n\nWith a form.\n\nBREAKING CHANGE: the old session cookie is gone");
  await page.getByTestId("cc-use").click();
  await expect(dialog).toHaveCount(0);
  await expect(message(page)).toHaveValue("feat(auth)!: add the login\n\nWith a form.\n\nBREAKING CHANGE: the old session cookie is gone");
  await page.getByTestId("git-commit").click();
  await expect(page.getByTestId("git-result")).toBeVisible();
  await expect(page.getByTestId("graph-row").first()).toContainText("feat(auth)!: add the login");
});

test("F-2 a scope with spaces is refused before it reaches the message", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await formAction(page, "Conventional commit…");
  const dialog = page.getByTestId("conventional-commit");
  await dialog.getByLabel("Description").fill("x");
  await dialog.getByLabel("Scope (optional)").fill("two words");
  await expect(page.getByTestId("cc-use")).toBeDisabled();
  await expect(dialog).toContainText("A scope is one word");
});

test("F-2 amend changes the last commit through the wizard, with a backup first", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  // Commit two of the three changed files; the third goes into the amended commit.
  await page.getByTestId("git-file-check").nth(2).uncheck();
  await message(page).fill("First try");
  await page.getByTestId("git-commit").click();
  await expect(page.getByTestId("git-file")).toHaveCount(1);
  await page.getByTestId("place-history").click();
  await expect(page.getByTestId("graph-row").first()).toContainText("First try");
  await page.getByTestId("place-changes").click();

  // The amend takes the files that are checked, and the new message.
  await page.getByTestId("git-file-check").first().check();
  await message(page).fill("Second, better try");
  // Wave 8: "Amend" is a box in the commit box (it loads the last message, the core plans first).
  await page.getByTestId("git-amend").check();
  await message(page).fill("Second, better try");
  await expect(page.getByTestId("git-commit")).toContainText("Amend");
  await page.getByTestId("git-commit").click();
  await expect(page.getByTestId("git-result")).toContainText("Amended");
  await expect(page.getByTestId("graph-row").first()).toContainText("Second, better try");
  await expect(page.getByTestId("git-file")).toHaveCount(0);
});

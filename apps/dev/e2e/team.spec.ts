// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 4, gate point D-7 on the mock: the page "Team rules" (rules, problems with their lines,
// trusting the hooks, "Create .gittailor.yml…") and the violations in the commit form before the
// commit. The mock reads `?team=demo|broken` (default: no file).

import { expect, test, type Page } from "@playwright/test";

const message = (page: Page) => page.getByTestId("git-message");
// The form's two inline places are taken by the staging mode and the profile; ours is in "More".
async function more(page: Page, name: RegExp) {
  await page.getByTestId("git-form-actions").getByRole("button", { name: "More commit message actions" }).click();
  return page.getByRole("menuitem", { name });
}
// The shell shows one hint at a time; the profile's "Commits as …" comes first, so dismiss it.
async function changes(page: Page) {
  await page.getByRole("button", { name: "All changes in the repository" }).click();
  const first = page.getByRole("button", { name: "Dismiss hint" });
  await expect(first).toBeVisible();
  await first.click();
}

test("D-7 the commit form names the rules the message breaks, before the commit", async ({ page }) => {
  await page.goto("/?open=1&identity=1&team=demo");
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await message(page).fill("add the login");
  await (await more(page, /Team rules: 1 to fix before committing/)).click();
  const list = page.getByTestId("team-violations");
  await expect(list).toContainText("type(scope): description");
  await expect(list.locator('[data-level="block"]')).toHaveCount(1);
  await list.getByRole("button", { name: "Back to the message" }).click();
  await message(page).fill("wip: add the login");
  await (await more(page, /Team rules: 1 to fix/)).click();
  await expect(page.getByTestId("team-violations")).toContainText('The type "wip" is not allowed');
  await page.getByRole("button", { name: "Back to the message" }).click();
  await message(page).fill("feat(ui): add the login");
  await page.getByTestId("git-form-actions").getByRole("button", { name: "More commit message actions" }).click();
  await expect(page.getByRole("menuitem", { name: /Team rules/ })).toHaveCount(0);
});

test("D-7 the changes view shows the same words as a hint while the message breaks a rule", async ({ page }) => {
  await page.goto("/?open=1&identity=1&team=demo");
  await message(page).fill("add the login");
  await changes(page);
  await expect(page.getByText("The team rules ask for changes to your commit message")).toBeVisible();
});

test("D-7 without a file the form says nothing", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await message(page).fill("add the login");
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await page.getByTestId("git-form-actions").getByRole("button", { name: "More commit message actions" }).click();
  await expect(page.getByRole("menuitem", { name: /Team rules/ })).toHaveCount(0);
});

test("D-7 the page shows the rules, a warning with its line, and the hooks wait for trust", async ({ page }) => {
  await page.goto("/?open=1&team=demo#settings/team");
  const rules = page.getByTestId("team-rules");
  await expect(rules).toContainText("main, release/*");
  await expect(rules.locator('[data-rule="commits"]')).toContainText("Conventional Commits");
  await expect(page.getByTestId("team-problems")).toContainText("line 14");
  await expect(page.getByTestId("team-problems")).toContainText("commits.colour");
  await expect(page.getByTestId("team-hooks")).toContainText("npm run lint");
  await expect(page.getByTestId("team-untrusted")).toBeVisible();
  await page.getByTestId("team-trust").click();
  await expect(page.getByTestId("team-trusted")).toBeVisible();
  await page.getByTestId("team-untrust").click();
  await expect(page.getByTestId("team-untrusted")).toBeVisible();
});

test("D-7 the hint names the hooks and the dialog shows the commands before trusting", async ({ page }) => {
  await page.goto("/?open=1&identity=1&team=demo");
  await changes(page);
  const hint = page.getByText("They wait for your trust and have not run.");
  await expect(hint).toBeVisible();
  await page.getByRole("button", { name: "Review hooks…" }).click();
  const dialog = page.getByTestId("team-trust-dialog");
  await expect(dialog).toContainText("pre-commit");
  await expect(dialog).toContainText("npm run lint");
  await page.getByTestId("team-trust-confirm").click();
  await expect(dialog).toHaveCount(0);
  await expect(hint).toHaveCount(0);
});

test("D-7 a broken file is an error shown to the user, not skipped", async ({ page }) => {
  await page.goto("/?open=1&identity=1&team=broken#settings/team");
  await expect(page.getByTestId("team-broken")).toContainText("does not apply");
  await expect(page.getByTestId("team-problems")).toContainText("line 7");
  await page.getByRole("button", { name: "Done" }).click();
  await message(page).fill("anything");
  await (await more(page, /Team rules: 1 to look at/)).click();
  await expect(page.getByTestId("team-violations")).toContainText("line 7");
});

test("D-7 Create .gittailor.yml… makes the file once", async ({ page }) => {
  await page.goto("/?open=1#settings/team");
  await page.getByTestId("team-init").click();
  await page.getByTestId("team-f-protected").fill("main, develop");
  await page.getByTestId("team-f-direct").selectOption("block");
  await page.getByTestId("team-create").click();
  await expect(page.getByTestId("team-done")).toHaveText("Created .gittailor.yml");
  await expect(page.getByTestId("team-rules")).toContainText("main, develop");
  await expect(page.getByTestId("team-rules")).toContainText("a direct commit blocks");
  await expect(page.getByTestId("team-init")).toHaveCount(0);
});

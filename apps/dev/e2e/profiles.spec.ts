// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 1, gate points E-5 and E-6 on the mock: a missing identity is asked for, not guessed; the
// changes view says who commits and the user can switch for one commit.

import { expect, test, type Page } from "@playwright/test";

const hint = (page: Page) => page.getByTestId("extension-git-hint");

async function openChanges(page: Page) {
  await page.goto("/?open=1");
  await page.getByTestId("git-all-changes").click();
  await expect(page.getByTestId("changes-row")).toHaveCount(3);
}

async function addProfile(page: Page, name: string, email: string, rule: { host: string; owner?: string } | null) {
  await page.getByTestId("profile-add").click();
  await page.getByTestId("profile-name").fill(name);
  await page.getByTestId("profile-identity-name").fill(name);
  await page.getByTestId("profile-identity-email").fill(email);
  if (rule) {
    await page.getByTestId("rule-add").click();
    await page.getByLabel("Rule", { exact: true }).selectOption("remote");
    await page.getByTestId("rule-host").fill(rule.host);
    if (rule.owner) await page.getByTestId("rule-owner").fill(rule.owner);
  }
  await page.getByTestId("profile-save").click();
  await expect(page.getByTestId("profile-form")).toHaveCount(0);
}

test("E-5 a missing identity is asked for instead of guessed", async ({ page }) => {
  await openChanges(page);
  await expect(hint(page)).toContainText("No name and email for commits yet");
  await page.getByTestId("git-message").fill("Add the thing");
  await page.getByTestId("git-commit").click();
  // Without a profile and a Git identity the commit form asks; nothing is committed yet.
  await expect(page.getByTestId("git-identity")).toBeVisible();
  await expect(page.getByTestId("git-identity-name")).toBeVisible();
});

test("E-5 a profile that applies is shown as who commits (remote rule)", async ({ page }) => {
  await openChanges(page);
  await hint(page).getByRole("button", { name: "Manage profiles" }).click();
  await addProfile(page, "Acme", "ada@acme.example", { host: "git.example.com", owner: "acme" });
  await expect(page.getByTestId("profile-row")).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(hint(page)).toContainText("Commits as Acme <ada@acme.example>");
  await expect(hint(page)).toContainText("remote rule");
});

test("E-6 the changes view shows who commits and lets the user switch for this commit", async ({ page }) => {
  await openChanges(page);
  await hint(page).getByRole("button", { name: "Manage profiles" }).click();
  await addProfile(page, "Acme", "ada@acme.example", { host: "git.example.com", owner: "acme" });
  await addProfile(page, "Home", "ada@home.example", null);
  await page.keyboard.press("Escape");
  await expect(hint(page)).toContainText("Commits as Acme <ada@acme.example>");

  await hint(page).getByRole("button", { name: "Change for this commit" }).click();
  await page.locator('[data-testid="profile-option"][data-profile="home"]').click();
  await expect(hint(page)).toContainText("Commits as Home <ada@home.example>");
  await expect(hint(page)).toContainText("chosen");

  // The switch holds for one commit only: after it the rules decide again.
  await page.getByTestId("git-message").fill("Add the thing");
  await page.getByTestId("git-commit").click();
  await expect(page.getByTestId("git-identity")).toHaveCount(0);
  await expect(page.getByTestId("git-result")).toBeVisible();
});

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 1, gate points B-2 and B-3 on the mock backend (the kit's in-memory repository, scenario
// `showcase`): the staging view shows the staged and the not staged side of a partly staged file,
// lines are chosen with the mouse and the keyboard, "commit without staging" is the default, and a
// discard can be restored. (Wave 8: there is no staging mode any more; the list stages per file.)

import { expect, test, type Page } from "@playwright/test";

const pane = (page: Page, side: "staged" | "unstaged") => page.locator(`[data-testid="staging-pane"][data-side="${side}"]`);
const lines = (page: Page, side: "staged" | "unstaged") => pane(page, side).getByTestId("staging-line");

async function openView(page: Page, path = "/README.md", query = "open=1") {
  await page.goto(`/?${query}`);
  // Wave 8: "Stage lines…" in the header of the inline diff opens the staging view of the file.
  await page.getByTestId("changes-row").and(page.locator(`[data-path="${path}"]`)).click();
  await page.getByTestId("changes-stage-lines").click();
  await expect(page.getByTestId("staging-view")).toBeVisible();
  await expect(page.getByTestId("staging-path")).toHaveText(path);
}

test("B-3 without staging is the default: the commit button commits the chosen files", async ({ page }) => {
  await page.goto("/?open=1");
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  await expect(page.getByTestId("git-staging")).toHaveCount(0);
  await page.getByTestId("git-file-check").and(page.locator("xpath=(//*[@data-testid='git-file-check'])[2]")).uncheck();
  await page.getByTestId("git-message").fill("Commit the chosen files");
  await page.getByTestId("git-commit").click();
  // The mock has no identity yet: the form asks once (strand E refines this), then commits.
  await page.getByRole("textbox", { name: "Name" }).fill("Ada Lovelace");
  await page.getByRole("textbox", { name: "Email" }).fill("ada@example.org");
  await page.getByRole("button", { name: "Save" }).click();
  // The two chosen files are committed; the one left out is still a change.
  await expect(page.getByTestId("git-file")).toHaveCount(1);
});

test("B-2 a file can be staged and unstaged from the list; it moves between the groups", async ({ page }) => {
  await page.goto("/?open=1");
  const row = page.getByTestId("git-file").and(page.locator('[data-path="/README.md"]'));
  await expect(page.locator('[data-testid="changes-group"][data-group="changes"]')).toBeVisible();
  await row.hover();
  await row.getByTestId("changes-stage").click();
  await expect(page.locator('[data-testid="changes-group"][data-group="staged"]')).toBeVisible();
  await expect(page.locator('[data-testid="git-file"][data-path="/README.md"]')).toBeVisible();
  await page.locator('[data-testid="git-file"][data-path="/README.md"]').hover();
  await page.locator('[data-testid="git-file"][data-path="/README.md"]').getByTestId("changes-stage").click();
  await expect(page.locator('[data-testid="changes-group"][data-group="staged"]')).toHaveCount(0);
});

test("B-2 the view shows both sides of a partly staged file; the mouse and the keyboard choose lines", async ({ page }) => {
  await openView(page, "/README.md", "open=1&readme=multi");
  await expect(lines(page, "unstaged").first()).toBeVisible();
  await expect(pane(page, "staged").getByTestId("staging-empty")).toBeVisible();
  const total = await lines(page, "unstaged").count();
  expect(total).toBeGreaterThanOrEqual(2);

  // Mouse: the first changed line.
  await lines(page, "unstaged").first().click();
  await expect(lines(page, "unstaged").first()).toHaveAttribute("data-chosen", "true");
  await page.getByTestId("staging-stage").click();
  await expect(page.getByTestId("staging-message")).toContainText("Staged 1 line");

  // Now both sides show something: the file is staged in part.
  await expect(lines(page, "staged")).toHaveCount(1);
  await expect(lines(page, "unstaged")).toHaveCount(total - 1);

  // Keyboard: focus the pane, arrow to the first line, Space chooses it, Enter stages it.
  await pane(page, "unstaged").getByRole("listbox").focus();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Space");
  await expect(lines(page, "unstaged").first()).toHaveAttribute("data-chosen", "true");
  await page.keyboard.press("Space");
  await expect(lines(page, "unstaged").first()).toHaveAttribute("data-chosen", "false");
  await page.keyboard.press("Space");
  await page.keyboard.press("Enter");
  await expect(lines(page, "staged")).toHaveCount(2);

  // The staged side can take lines back.
  await pane(page, "staged").getByRole("listbox").focus();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Space");
  await page.getByTestId("staging-unstage").click();
  await expect(lines(page, "staged")).toHaveCount(1);
});

test("B-4 a discard keeps a copy and Restore brings the lines back", async ({ page }) => {
  await openView(page);
  await expect(lines(page, "unstaged")).toHaveCount(1);
  await page.getByTestId("staging-hunk-check").first().check();
  await page.getByTestId("staging-discard").click();
  await expect(page.getByTestId("staging-message")).toContainText("A copy of the file was kept");
  await expect(pane(page, "unstaged").getByTestId("staging-empty")).toBeVisible();
  await page.getByTestId("staging-restore").click();
  await expect(page.getByTestId("staging-message")).toContainText("Restored");
  await expect(lines(page, "unstaged")).toHaveCount(1);
});

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 4, gate point C-4 on the mock backend: pick a lesson, see the task with its hint and "How to
// do it on the command line", watch the tick appear without reloading, and play `first-commit`
// and `merge-conflict` through to the end. (The real repositories and every solving path:
// `cargo test -p gt-app --test practice`.)

import { expect, test, type Page } from "@playwright/test";

async function openPractice(page: Page) {
  await page.getByTestId("git-repository-actions").getByRole("button", { name: "More repository actions" }).click();
  await page.getByRole("menuitem", { name: "Practice…" }).click();
  await expect(page.getByTestId("lesson")).toHaveCount(6);
}

// Wave 8: the practice view takes the main area, the changes (and the commit box) are what it is
// closed over; the Practice action brings it back, with the ticks up to date.
const closeView = (page: Page) => page.getByTestId("git-view-close").click();

const task = (page: Page, id: string) => page.locator(`[data-testid="practice-task"][data-task="${id}"]`);

async function startLesson(page: Page, id: string) {
  await page.goto("/?open=1");
  await openPractice(page);
  await page.locator(`[data-testid="lesson"][data-lesson="${id}"]`).getByTestId("lesson-start").click();
  await expect(page.getByTestId("practice-session")).toHaveAttribute("data-lesson", id);
}

test("C-4 six lessons are offered; a started lesson shows its tasks, hint and the command line", async ({ page }) => {
  await page.goto("/?open=1");
  await openPractice(page);
  const names = await page.getByTestId("lesson").locator("h3").allTextContents();
  expect(names).toEqual([
    "Your first commit",
    "Branch and merge",
    "Resolve a merge conflict",
    "Tidy your history with an interactive rebase",
    "Undo almost anything",
    "Rescue a secret",
  ]);
  await page.locator('[data-testid="lesson"][data-lesson="first-commit"]').getByTestId("lesson-start").click();
  await expect(page.getByTestId("practice-count")).toHaveText("0 of 3 done");
  await expect(page.getByTestId("practice-task")).toHaveCount(3);
  const first = task(page, "stage");
  await first.getByText("Hint").click();
  await expect(first.getByTestId("practice-hint")).toContainText("Changes view");
  await first.getByText("How to do it on the command line").click();
  await expect(first.getByTestId("practice-command")).toHaveText("git add shopping-list.txt");
});

test("C-4 first-commit played through: commit, push, every task ticked without a reload", async ({ page }) => {
  await page.goto("/?open=1");
  await openPractice(page);
  await page.locator('[data-testid="lesson"][data-lesson="first-commit"]').getByTestId("lesson-start").click();
  await expect(page.getByTestId("practice-session")).toHaveAttribute("data-lesson", "first-commit");
  // The practice repository is the active tab; the changes show its one new file.
  await closeView(page);
  await expect(page.getByTestId("git-file")).toHaveCount(1);
  await expect(page.getByTestId("git-file")).toContainText("shopping-list.txt");
  await expect(page.getByTestId("git-file")).toContainText("shopping-list.txt");
  await page.getByTestId("git-message").fill("Add a shopping list");
  await page.getByTestId("git-commit").click();
  await expect(page.getByTestId("git-result")).toBeVisible();
  await openPractice(page);
  await expect(page.getByTestId("practice-count")).toHaveText("2 of 3 done", { timeout: 10_000 });
  await expect(task(page, "stage")).toHaveAttribute("data-done", "true");
  await expect(task(page, "commit")).toHaveAttribute("data-done", "true");
  await expect(task(page, "push")).toHaveAttribute("data-done", "false");

  await page.getByTestId("git-sync-menu").click();
  await page.getByRole("menuitem", { name: "Push" }).click();
  await openPractice(page);
  await expect(page.getByTestId("practice-count")).toHaveText("3 of 3 done", { timeout: 10_000 });
  await expect(page.getByTestId("practice-finished")).toBeVisible();
});

test("C-4 merge-conflict played through: merge, take their side, finish with a commit", async ({ page }) => {
  await startLesson(page, "merge-conflict");
  await expect(page.getByTestId("practice-count")).toHaveText("0 of 4 done");

  // Merge `curry-night` into `main` from the graph.
  await page.getByTestId("git-tool-graph").click();
  await page.getByTestId("graph-row").filter({ hasText: "Cook curry" }).click({ button: "right" });
  await page.getByRole("menuitem", { name: /^curry-night/ }).click();
  await page.getByRole("menuitem", { name: /^Merge into main/ }).click();
  await page.getByTestId("git-wizard-confirm").click();
  await page.getByTestId("git-wizard-resolve").click();

  // The merge stopped on `menu.txt`: take their side.
  const file = page.getByTestId("merge-file");
  await expect(file).toHaveAttribute("data-path", "menu.txt");
  await file.getByTestId("merge-by-line").click();
  await page.getByTestId("text-merge-theirs").click();
  await page.getByTestId("text-merge-resolve").click();

  // Resolved but not yet committed: the first two tasks are done.
  await page.getByTestId("git-repository-actions").getByRole("button", { name: "More repository actions" }).click();
  await page.getByRole("menuitem", { name: "Practice…" }).click();
  await expect(page.getByTestId("practice-count")).toHaveText("2 of 4 done");
  await expect(task(page, "merge")).toHaveAttribute("data-done", "true");
  await expect(task(page, "resolve")).toHaveAttribute("data-done", "true");
  await expect(task(page, "finish")).toHaveAttribute("data-done", "false");

  await closeView(page);
  await page.getByTestId("git-message").fill("Merge curry-night");
  await page.getByTestId("git-commit").click();
  await openPractice(page);
  await expect(page.getByTestId("practice-count")).toHaveText("4 of 4 done", { timeout: 10_000 });
  await expect(page.getByTestId("practice-finished")).toBeVisible();
});

test("C-4 start over and remove", async ({ page }) => {
  await startLesson(page, "first-commit");
  await closeView(page);
  await page.getByTestId("git-message").fill("Add a shopping list");
  await page.getByTestId("git-commit").click();
  await openPractice(page);
  await expect(page.getByTestId("practice-count")).toHaveText("2 of 3 done", { timeout: 10_000 });
  await page.getByTestId("practice-reset").click();
  await expect(page.getByTestId("practice-count")).toHaveText("0 of 3 done", { timeout: 10_000 });
  await expect(page.getByTestId("practice-notice")).toContainText("Undo with");
  await closeView(page);
  await expect(page.getByTestId("git-file")).toHaveCount(1);
  await openPractice(page);
  await page.getByTestId("practice-remove").click();
  // The practice tab is closed; the lesson list no longer shows a session.
  await openPractice(page);
  await expect(page.getByTestId("practice-session")).toHaveCount(0);
});

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 3, gate point A-9 on the mock backend: the interactive rebase editor (reorder by mouse and
// keyboard, reword, edit, squash, fixup, drop, autosquash, preview before the start), the progress
// banner with continue, skip and abort for an `edit` stop and a conflict, and drag and drop in the
// graph (a commit on a branch is a cherry-pick, a branch on a branch a merge or a rebase, a commit
// on another row of its line a reorder), each followed by ⌘/Ctrl+Z that restores the graph.
//
// The demo (`showcase`): main is two commits ahead of origin/main ("Extend the library", then "Say
// what the old notes are"), nothing of it on a remote, and the working copy has three changes.

import { expect, test, type Page } from "@playwright/test";

// The machine may be busy with other strands: the flows are long.
// eslint-disable-next-line no-empty-pattern
test.beforeEach(({}, testInfo) => testInfo.setTimeout(90_000));

const A = "Extend the library";
const B = "Say what the old notes are";

const editor = (page: Page) => page.getByTestId("rebase-editor");
const rows = (page: Page) => page.getByTestId("rebase-row");
const row = (page: Page, subject: string) => rows(page).filter({ hasText: subject });
const subjects = (page: Page) => page.getByTestId("rebase-subject");
const graphRow = (page: Page, summary: string) =>
  page.getByTestId("graph-row").filter({ has: page.getByTestId("graph-summary").getByText(summary, { exact: true }) });
const hint = (page: Page) => page.getByTestId("undo-hint");

/** The summaries of the first `n` rows of the graph, newest first. */
async function top(page: Page, n: number): Promise<string[]> {
  const all = await page.getByTestId("graph-summary").allTextContents();
  return all.slice(0, n);
}

/** The graph reads the repository when it opens: another view first, so it is a fresh one. */
async function showGraph(page: Page) {
  await page.getByTestId("git-tool-gt-files").click();
  await page.getByTestId("git-tool-graph").click();
  await expect(page.getByTestId("graph-row").first()).toBeVisible();
}

async function openGraph(page: Page, query = "") {
  await page.goto(`/?open=1&identity=1${query}`);
  await page.getByTestId("git-tool-graph").click();
  await expect(page.getByTestId("graph-row").first()).toBeVisible();
}

/** The editor on the two unpublished commits of main (right-click the older one); returns the top of the graph before. */
async function openEditor(page: Page): Promise<string[]> {
  await openGraph(page);
  const before = await top(page, 3);
  await graphRow(page, A).first().click({ button: "right" });
  await page.getByRole("menuitem", { name: "Interactive rebase from here…" }).click();
  await expect(editor(page)).toBeVisible();
  await expect(rows(page)).toHaveCount(2);
  return before;
}

/** Moves the focus out of every text field (the shortcuts are the app's again). */
async function leaveFields(page: Page) {
  await page.getByTestId("repository-view").click({ position: { x: 5, y: 5 } }).catch(() => {});
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
}

async function undo(page: Page) {
  await leaveFields(page);
  await page.keyboard.press("ControlOrMeta+z");
  await expect(page.getByTestId("undo-hint-text")).toContainText("Undid:");
}

async function chooseKind(page: Page, subject: string, kind: string) {
  await row(page, subject).getByTestId("rebase-kind").click();
  await page.getByRole("menuitem", { name: new RegExp(`^${kind}\\b`) }).click();
  await expect(row(page, subject)).toHaveAttribute("data-kind", kind.toLowerCase());
}

test("A-9 the editor lists the commits oldest first with who and when", async ({ page }) => {
  await openEditor(page);
  await expect(subjects(page)).toHaveText([A, B]);
  await expect(page.getByTestId("rebase-title")).toHaveText("Rebase main onto " + (await page.getByTestId("rebase-title").innerText()).split(" onto ")[1]!);
  await expect(rows(page).first()).toContainText("Ada Lovelace");
  await expect(page.getByTestId("rebase-published-badge")).toHaveCount(0);
  await expect(page.getByTestId("rebase-summary")).toHaveText("2 commits replayed (as they are)");
});

test("A-9 reorder by keyboard, then start, then ⌘/Ctrl+Z restores the graph", async ({ page }) => {
  const before = await openEditor(page);
  await row(page, B).locator(".line").focus();
  await page.keyboard.press("Alt+ArrowUp");
  await expect(subjects(page)).toHaveText([B, A]);
  // Focus stays with the moved row, so the next key moves the same one.
  await page.keyboard.press("Alt+ArrowDown");
  await expect(subjects(page)).toHaveText([A, B]);
  await page.keyboard.press("Alt+ArrowUp");
  await expect(page.getByTestId("rebase-summary")).toContainText("2 commits replayed");

  await page.getByTestId("rebase-start").click();
  await expect(editor(page)).toHaveCount(0);
  await showGraph(page);
  await expect.poll(() => top(page, 2)).toEqual([A, B]);
  await expect(hint(page)).toBeVisible();

  await undo(page);
  await showGraph(page);
  await expect.poll(() => top(page, 3)).toEqual(before);
});

test("A-9 reorder by mouse", async ({ page }) => {
  await openEditor(page);
  await row(page, B).locator(".line").dragTo(row(page, A), { targetPosition: { x: 200, y: 4 } });
  await expect(subjects(page)).toHaveText([B, A]);
  await row(page, B).locator(".line").dragTo(row(page, A), { targetPosition: { x: 200, y: 30 } });
  await expect(subjects(page)).toHaveText([A, B]);
});

test("A-9 reword, squash, fixup and drop by menu and by key", async ({ page }) => {
  const before = await openEditor(page);

  // Squash B into A with a message of our own.
  await row(page, B).locator(".line").focus();
  await page.keyboard.press("s");
  await expect(row(page, B)).toHaveAttribute("data-kind", "squash");
  await row(page, B).getByTestId("rebase-message").fill("Both in one");
  await expect(page.getByTestId("rebase-summary")).toHaveText("2 commits replayed: 1 squash");
  await page.getByTestId("rebase-start").click();
  await expect(editor(page)).toHaveCount(0);
  await showGraph(page);
  await expect.poll(() => top(page, 2)).toEqual(["Both in one", "Merge feature/auth into main"]);
  await undo(page);
  await showGraph(page);
  await expect.poll(() => top(page, 3)).toEqual(before);

  // Reword A through the menu, fixup is refused as the first commit, drop B by key.
  await graphRow(page, A).first().click({ button: "right" });
  await page.getByRole("menuitem", { name: "Interactive rebase from here…" }).click();
  await expect(rows(page)).toHaveCount(2);
  await chooseKind(page, A, "Fixup");
  await expect(page.getByTestId("rebase-problem")).toContainText("first commit cannot be squashed");
  await expect(page.getByTestId("rebase-start")).toBeDisabled();
  await chooseKind(page, A, "Reword");
  await expect(row(page, A).getByTestId("rebase-message")).toHaveValue(A);
  await row(page, A).getByTestId("rebase-message").fill("Extend it");
  await row(page, B).locator(".line").focus();
  await page.keyboard.press("d");
  await expect(row(page, B)).toHaveAttribute("data-kind", "drop");
  await expect(page.getByTestId("rebase-problem")).toHaveCount(0);
  await page.getByTestId("rebase-start").click();
  await showGraph(page);
  await expect.poll(() => top(page, 2)).toEqual(["Extend it", "Merge feature/auth into main"]);
  await expect(graphRow(page, B)).toHaveCount(0);
  await undo(page);
  await showGraph(page);
  await expect.poll(() => top(page, 3)).toEqual(before);
});

test("A-9 autosquash folds a fixup! commit into its target", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  // A fixup! commit for A, made with the commit form (only README.md, nothing else).
  await page.getByTestId("git-file-check").nth(1).uncheck();
  await page.getByTestId("git-file-check").nth(2).uncheck();
  await page.getByTestId("git-message").fill(`fixup! ${A}`);
  await page.getByTestId("git-commit").click();
  await expect(page.getByTestId("git-log-row").first()).toContainText(`fixup! ${A}`);
  await page.getByTestId("git-tool-graph").click();
  await graphRow(page, A).first().click({ button: "right" });
  await page.getByRole("menuitem", { name: "Interactive rebase from here…" }).click();
  await expect(subjects(page)).toHaveText([A, B, `fixup! ${A}`]);
  await expect(page.getByTestId("rebase-fixup-of")).toHaveCount(1);

  await page.getByTestId("rebase-autosquash").check();
  await expect(subjects(page)).toHaveText([A, `fixup! ${A}`, B]);
  await expect(row(page, `fixup! ${A}`)).toHaveAttribute("data-kind", "fixup");
  await expect(page.getByTestId("rebase-summary")).toContainText("1 fixup");
  await page.getByTestId("rebase-start").click();
  await showGraph(page);
  await expect.poll(() => top(page, 2)).toEqual([B, A]);
  await expect(graphRow(page, `fixup! ${A}`)).toHaveCount(0);
  await undo(page);
  await showGraph(page);
  await expect.poll(() => top(page, 3)).toEqual([`fixup! ${A}`, B, A]);
});

test("A-9 the preview shows the result and changes nothing until the start", async ({ page }) => {
  const before = await openEditor(page);
  await row(page, A).locator(".line").focus();
  await page.keyboard.press("d");
  await page.getByTestId("rebase-preview").click();
  const view = page.getByTestId("rebase-preview-view");
  await expect(view).toBeVisible();
  await expect(page.getByTestId("rebase-preview-summary")).toContainText("Rebase main onto");
  await expect(page.getByTestId("rebase-preview-refs")).toContainText("main:");
  await expect(view.getByTestId("dryrun-graph").getByTestId("graph-row").first()).toContainText(B);
  await expect(page.getByTestId("rebase-preview-files")).toContainText("src/lib.txt");
  await expect(view).toContainText("nothing in the repository has changed yet");
  // Editing makes the preview stale.
  await row(page, B).locator(".line").focus();
  await page.keyboard.press("p");
  await row(page, A).locator(".line").focus();
  await page.keyboard.press("p");
  await expect(view).toHaveCount(0);
  // The graph behind it is untouched.
  await page.getByTestId("rebase-cancel").click();
  await showGraph(page);
  expect(await top(page, 3)).toEqual(before);
  await expect(hint(page)).toHaveCount(0);
});

test("A-9 a stop at edit shows the progress; continue finishes, abort leaves everything as it was", async ({ page }) => {
  const before = await openEditor(page);
  await chooseKind(page, A, "Edit");
  await page.getByTestId("rebase-start").click();
  const progress = page.getByTestId("rebase-progress");
  await expect(progress).toBeVisible();
  await expect(page.getByTestId("rebase-progress-step")).toHaveText("Step 1 of 2");
  await expect(page.getByTestId("rebase-progress-why")).toContainText("Stopped to edit this commit");
  await expect(page.getByTestId("rebase-progress-todo").locator("li")).toHaveCount(1);
  // The Git panel says so as well.
  await expect(page.locator('[data-testid="extension-action"][data-action="rebase/progress"]')).toHaveText("Rebase paused: step 1 of 2");

  // The graph carries a hint with the way back into it.
  // (The shell shows one hint at a time and the signature and radar hints go first: dismiss them.)
  await showGraph(page);
  for (let i = 0; i < 4 && (await page.getByTestId("extension-git-hint").filter({ hasText: "Rebase paused" }).count()) === 0; i++) {
    await page.getByRole("button", { name: "Dismiss hint" }).click();
  }
  await expect(page.getByTestId("extension-git-hint")).toContainText("Rebase paused at step 1 of 2.");
  await page.getByTestId("hint-action").filter({ hasText: "Show" }).click();
  await expect(progress).toBeVisible();

  // Abort: nothing changed.
  await page.getByTestId("rebase-abort").click();
  await expect(progress).toHaveCount(0);
  await showGraph(page);
  expect(await top(page, 3)).toEqual(before);

  // Again, and continue.
  await graphRow(page, A).first().click({ button: "right" });
  await page.getByRole("menuitem", { name: "Interactive rebase from here…" }).click();
  await chooseKind(page, A, "Edit");
  await row(page, B).locator(".line").focus();
  await page.keyboard.press("Alt+ArrowUp");
  await page.getByTestId("rebase-start").click();
  // B moved up, so the edit of A stops at the second step.
  await expect(page.getByTestId("rebase-progress-step")).toHaveText("Step 2 of 2");
  await page.getByTestId("rebase-continue").click();
  await expect(progress).toHaveCount(0);
  await showGraph(page);
  await expect.poll(() => top(page, 2)).toEqual([A, B]);
  await undo(page);
  await showGraph(page);
  await expect.poll(() => top(page, 3)).toEqual(before);
});

test("A-9 a reword without a message asks for it when it gets there", async ({ page }) => {
  await openEditor(page);
  await chooseKind(page, A, "Reword");
  await row(page, A).getByTestId("rebase-message").fill("");
  await page.getByTestId("rebase-start").click();
  await expect(page.getByTestId("rebase-progress-why")).toContainText("needs its new message");
  await page.getByTestId("rebase-progress-message").fill("A better message");
  await page.getByTestId("rebase-continue").click();
  await expect(page.getByTestId("rebase-progress")).toHaveCount(0);
  await showGraph(page);
  await expect.poll(() => top(page, 2)).toEqual([B, "A better message"]);
});

test("A-9 pull with rebase stops on a conflict; skip, continue and abort", async ({ page }) => {
  await page.goto("/?open=1&identity=1&incoming=conflict");
  await page.getByTestId("git-tool-graph").click();
  // The mock shows "Their line" too, before the fetch: a commit on the server nothing points to yet.
  const before = await top(page, 4);
  expect(before).toEqual(["Their line", "Our line", B, A]);

  const pull = async () => {
    // The status bar's hint would sit over the menu.
    await expect(hint(page)).toHaveCount(0, { timeout: 10_000 });
    await page.getByRole("button", { name: "More repository actions" }).click();
    await page.getByRole("menuitem", { name: "Pull with rebase" }).click();
    await expect(page.getByTestId("rebase-progress")).toBeVisible();
  };

  // The commands live in the Git panel's menu.
  await pull();
  await expect(page.getByTestId("rebase-progress-why")).toContainText("Conflict in 1 file");
  await expect(page.getByTestId("rebase-progress-conflicts")).toContainText("/README.md");
  await expect(page.getByTestId("rebase-progress-step")).toHaveText("Step 3 of 3");
  // Abort: as it was.
  await page.getByTestId("rebase-abort").click();
  await showGraph(page);
  expect(await top(page, 4)).toEqual(before);

  // Skip our line: the others stay, on top of their line.
  await pull();
  await page.getByTestId("rebase-skip").click();
  await expect(page.getByTestId("rebase-progress")).toHaveCount(0);
  await showGraph(page);
  await expect.poll(() => top(page, 3)).toEqual([B, A, "Their line"]);
  await undo(page);
  await showGraph(page);
  await expect.poll(() => top(page, 4)).toEqual(before);

  // Continue after resolving: our line lands on theirs.
  await pull();
  await page.getByTestId("rebase-continue").click();
  await expect(page.getByTestId("rebase-progress")).toHaveCount(0);
  await showGraph(page);
  await expect.poll(() => top(page, 4)).toEqual(["Our line", B, A, "Their line"]);
  await undo(page);
  await showGraph(page);
  await expect.poll(() => top(page, 4)).toEqual(before);
});

// ---- Drag and drop in the graph ----

const label = (page: Page, summary: string, ref: string) => graphRow(page, summary).first().locator(`[data-ref="${ref}"]`);

test("A-9 a commit dropped on a branch label is a cherry-pick: plan, run, then ⌘/Ctrl+Z", async ({ page }) => {
  // diverged: origin/main has a commit main has not ("Update the app").
  await openGraph(page, "&scenario=diverged");
  const before = await top(page, 3);
  await graphRow(page, "Update the app").first().dragTo(label(page, "Describe the project better", "refs/heads/main"));
  await page.getByRole("menuitem", { name: /Copy this commit onto main/ }).click();
  // The plan first.
  const plan = page.getByRole("dialog");
  await expect(plan).toBeVisible();
  await expect(plan).toContainText("Copy a commit here");
  await expect(plan).toContainText("Copies the changes of \"Update the app\" onto main as a new commit.");
  await plan.getByRole("button", { name: "Copy commit" }).click();
  await expect(plan).toContainText("Copied");
  await plan.getByRole("button", { name: "Done" }).click();
  await expect(plan).toHaveCount(0);
  await showGraph(page);
  await expect.poll(() => top(page, 1)).toEqual(["Update the app"]);
  await undo(page);
  await showGraph(page);
  await expect.poll(() => top(page, 3)).toEqual(before);
});

test("A-9 a branch dropped on a branch: merge or rebase", async ({ page }) => {
  await openGraph(page, "&scenario=diverged");
  const before = await top(page, 3);
  const main = label(page, "Describe the project better", "refs/heads/main");
  const origin = label(page, "Update the app", "refs/remotes/origin/main");

  // origin/main onto main: merge it in (plan, then run).
  await origin.dragTo(main);
  await expect(page.getByRole("menuitem", { name: "Rebase origin/main onto main…" })).toHaveCount(0);
  await page.getByRole("menuitem", { name: "Merge origin/main into main…" }).click();
  const plan = page.getByRole("dialog");
  await expect(plan).toBeVisible();
  await expect(plan).toContainText("What happens");
  await plan.getByRole("button", { name: /^Merge/ }).click();
  await expect(plan.getByRole("button", { name: "Done" })).toBeVisible();
  await plan.getByRole("button", { name: "Done" }).click();
  await expect(plan).toHaveCount(0);
  await showGraph(page);
  await expect.poll(() => top(page, 1)).toEqual(["Merge origin/main into main"]);
  await undo(page);
  await showGraph(page);
  await expect.poll(() => top(page, 3)).toEqual(before);

  // main onto origin/main: the editor, with the preview, then the rebase.
  await main.dragTo(label(page, "Update the app", "refs/remotes/origin/main"));
  await expect(page.getByRole("menuitem", { name: /^Merge main into/ })).toHaveCount(0);
  await page.getByRole("menuitem", { name: "Rebase main onto origin/main…" }).click();
  await expect(editor(page)).toBeVisible();
  await expect(subjects(page)).toHaveText(["Describe the project better"]);
  await page.getByTestId("rebase-preview").click();
  await expect(page.getByTestId("rebase-preview-view")).toBeVisible();
  await page.getByTestId("rebase-start").click();
  await showGraph(page);
  await expect.poll(() => top(page, 2)).toEqual(["Describe the project better", "Update the app"]);
  await undo(page);
  await showGraph(page);
  await expect.poll(() => top(page, 3)).toEqual(before);
});

test("A-9 a commit dropped on another row of its line reorders it as an interactive rebase", async ({ page }) => {
  await openGraph(page);
  const before = await top(page, 3);
  const target = graphRow(page, A).first();
  const box = (await target.boundingBox())!;
  // The lower half of "Extend the library" is the older side: B goes below A.
  await graphRow(page, B).first().dragTo(target, { targetPosition: { x: 200, y: box.height - 3 } });
  await page.getByRole("menuitem", { name: "Move the commit below this one (interactive rebase)…" }).click();
  await expect(editor(page)).toBeVisible();
  // Prefilled with the new order: B first, then A.
  await expect(subjects(page)).toHaveText([B, A]);
  await page.getByTestId("rebase-preview").click();
  await expect(page.getByTestId("rebase-preview-view")).toBeVisible();
  await page.getByTestId("rebase-start").click();
  await showGraph(page);
  await expect.poll(() => top(page, 2)).toEqual([A, B]);
  await undo(page);
  await showGraph(page);
  await expect.poll(() => top(page, 3)).toEqual(before);
});

// Wave 5, gate point W5-3: a plan source of an add-on (the harness's demo add-on) fills the editor.

test("W5-3 a plan source proposes an order; Reset brings the todo back; an unknown commit is refused; nothing runs without Start", async ({ page }) => {
  await openGraph(page, "&addons=demo");
  const before = await top(page, 3);
  await graphRow(page, A).first().click({ button: "right" });
  await page.getByRole("menuitem", { name: "Interactive rebase from here…" }).click();
  await expect(rows(page)).toHaveCount(2);
  await expect(subjects(page)).toHaveText([A, B]);

  await page.getByTestId("rebase-suggest-demo-reverse").click();
  await expect(subjects(page)).toHaveText([B, A]);
  await expect(page.getByTestId("rebase-suggest-notes")).toContainText("Reversed the order");

  // The preview shows what the proposal would do; the repository is untouched.
  await page.getByTestId("rebase-preview").click();
  await expect(page.getByTestId("rebase-preview-view")).toBeVisible();

  await page.getByTestId("rebase-reset").click();
  await expect(subjects(page)).toHaveText([A, B]);

  // A proposal with a commit that is not in the rebase is refused and shown.
  await page.getByTestId("rebase-suggest-demo-alien").click();
  await expect(page.getByTestId("rebase-suggest-error")).toContainText("not in this rebase");
  await expect(subjects(page)).toHaveText([A, B]);

  // Nothing ran: the graph is as before; Start does the rebase, and Undo takes it back.
  await page.getByTestId("rebase-suggest-demo-reverse").click();
  await expect(subjects(page)).toHaveText([B, A]);
  await page.getByTestId("rebase-start").click();
  await expect(editor(page)).toHaveCount(0);
  await showGraph(page);
  expect(await top(page, 3)).not.toEqual(before);
  await undo(page);
  await showGraph(page);
  expect(await top(page, 3)).toEqual(before);
});

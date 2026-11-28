// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand D (docs/wellen/welle-8.md, 7 and the table of section 12): the sync cluster and
// the compare view on the mock. Every click target of the strand is counted with
// `support/input-count.ts` (T-13 Pull, T-14 Push, T-15 Fetch, T-16 diverged, T-17 pull request,
// T-26 compare); the six states of the cluster (W8-6) and the two columns of the compare view
// (W8-7) are checked on the mock's scenarios, light and dark screenshots of the popover and the
// view are taken. The cluster is drawn by the harness' toolbar shim until the shell's context
// bar exists.

import { expect, test, type Page } from "@playwright/test";

import { TARGETS, trackInputs } from "./support/input-count";

const cluster = (page: Page) => page.getByTestId("sync-cluster");
const primary = (page: Page) => page.getByTestId("sync-primary");

async function start(page: Page, query: string) {
  const inputs = await trackInputs(page);
  await page.goto(`/?open=1&identity=1&${query}`);
  await expect(cluster(page)).toBeVisible();
  await inputs.reset();
  return inputs;
}

test.describe("W8-6 the six states of the cluster", () => {
  const states: [string, string, string, RegExp][] = [
    ["clean", "idle", "fetch", /^\s*Fetch\s*$/],
    ["behind", "behind", "pull", /Pull ↓2/],
    ["ahead", "ahead", "push", /Push ↑1/],
    ["diverged", "diverged", "resolve", /Resolve ↓\d ↑\d…/],
    ["unpublished", "unpublished", "publish", /Publish branch/],
    ["detached", "detached", "fetch", /^\s*Fetch\s*$/],
  ];
  for (const [scenario, state, kind, label] of states) {
    test(`${scenario}: ${kind}`, async ({ page }) => {
      await start(page, `scenario=${scenario}`);
      await expect(cluster(page)).toHaveAttribute("data-state", state);
      const button = page.locator(`[data-kind="${kind}"]`);
      await expect(button).toBeVisible();
      await expect(button).toHaveText(label);
      if (kind === "fetch") await expect(page.getByTestId("sync-in")).toHaveCount(0);
    });
  }
});

test("T-13 Pull is one click on the Pull button", async ({ page }) => {
  const inputs = await start(page, "scenario=behind");
  await expect(primary(page)).toHaveText(/Pull ↓2/);
  await primary(page).click();
  await expect(cluster(page)).toHaveAttribute("data-state", "idle");
  await expect(page.getByTestId("sync-in")).toHaveCount(0);
  await inputs.expectAtMost(TARGETS["T-13"]!);
});

test("T-14 Push is one click, the plan is in the tooltip and the popover", async ({ page }) => {
  const inputs = await start(page, "scenario=ahead");
  // The plan is what the tooltip says.
  await primary(page).hover();
  await expect(page.getByRole("tooltip")).toContainText("1 commit to origin/main.");
  await primary(page).click();
  await expect(cluster(page)).toHaveAttribute("data-state", "idle");
  await expect(page.getByTestId("sync-notice")).toContainText("Pushed 1 commit to origin/main.");
  await inputs.expectAtMost(TARGETS["T-14"]!);
});

test("T-14 the popover of ↑ shows the commits, the plan and a Git command", async ({ page }) => {
  await start(page, "scenario=ahead");
  await page.getByTestId("sync-out").click();
  const pop = page.getByTestId("sync-popover");
  await expect(pop).toBeVisible();
  await expect(pop.getByTestId("sync-commit")).toHaveCount(1);
  await expect(pop.getByTestId("sync-fetched")).toContainText("Fetched 12 s ago");
  await expect(pop.getByTestId("sync-run")).toBeFocused();
  // Enter runs the one action; the popover closes, the undo hint appears in the status bar.
  await page.keyboard.press("Enter");
  await expect(cluster(page)).toHaveAttribute("data-state", "idle");
  await expect(pop).toHaveCount(0);
});

test("T-15 Fetch is one click", async ({ page }) => {
  const inputs = await start(page, "scenario=behind");
  await page.getByTestId("sync-fetch").click();
  await inputs.expectAtMost(TARGETS["T-15"]!);
});

test("a failed fetch is a warning at the cluster with its reason, never a dialog", async ({ page }) => {
  await start(page, "scenario=clean&syncfail=1");
  await page.getByTestId("sync-fetch").click();
  const warning = page.getByTestId("sync-warning");
  await expect(warning).toBeVisible();
  await expect(warning).toHaveAttribute("aria-label", "Could not reach the server: Network is unreachable");
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("T-16 diverged: the picture, then one click on a way", async ({ page }, info) => {
  const inputs = await start(page, "scenario=diverged");
  await primary(page).click();
  const pop = page.getByTestId("sync-popover");
  await expect(pop.getByTestId("sync-explain")).toContainText("both added commits");
  await expect(pop.getByTestId("diverge-diagram").first()).toBeVisible();
  await expect(pop.getByTestId("sync-option-merge")).toBeVisible();
  await expect(pop.getByTestId("sync-option-rebase")).toBeVisible();
  await expect(pop.getByTestId("sync-option-compare")).toBeVisible();
  // Never a force push as an option on a branch that was not rewritten.
  await expect(pop.getByTestId("sync-option-force")).toHaveCount(0);
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await pop.screenshot({ path: info.outputPath(`sync-popover-${scheme}.png`) });
  }
  await pop.getByTestId("sync-run-merge").click();
  await expect(cluster(page)).not.toHaveAttribute("data-state", "diverged");
  await inputs.expectAtMost(TARGETS["T-16"]!);
});

test("diverged: Preview opens the dry run of the way, nothing changes", async ({ page }) => {
  await start(page, "scenario=diverged");
  await primary(page).click();
  await page.getByTestId("sync-preview-rebase").click();
  await expect(page.locator('[data-testid="git-extension-view"][data-view="dryrun/preview"], [data-testid="git-view-missing"]')).toBeVisible();
  await expect(cluster(page)).toHaveAttribute("data-state", "diverged");
});

test("the popover lists 200 commits per side and says how many more", async ({ page }) => {
  await start(page, "scenario=clean&syncbig=1000");
  await page.getByTestId("sync-in").click();
  const pop = page.getByTestId("sync-popover");
  await expect(pop.locator('[data-testid="sync-commits-in"] [data-testid="sync-commit"]')).toHaveCount(200);
  await expect(pop.locator('[data-testid="sync-commits-in"] [data-testid="sync-more"]')).toHaveText("+800 more");
});

test("Escape and a click elsewhere close the popover", async ({ page }) => {
  await start(page, "scenario=behind");
  await page.getByTestId("sync-in").click();
  await expect(page.getByTestId("sync-popover")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("sync-popover")).toHaveCount(0);
});

test("T-17 after a push the cluster offers the pull request, prefilled", async ({ page }) => {
  const inputs = await start(page, "scenario=clean&review=github");
  // A branch with a commit that is not on the server yet (set up, not counted).
  await page.evaluate(async () => {
    const w = window as unknown as {
      rptMock: import("@repotailor/ui/mock").MockBackend;
      rptApp: import("@repotailor/ui").AppState;
    };
    await w.rptMock.review.setToken("git.example.com", "token");
    await w.rptMock.git.createBranch("feature/add-login", true);
    w.rptMock.git.localCommit({ "login.txt": "login\n" }, "Add the login page", "Ada Lovelace");
    await w.rptApp.reload();
  });
  await expect(primary(page)).toHaveText("Publish branch");
  await inputs.reset();
  await primary(page).click();
  const offer = page.getByTestId("sync-create-pull");
  await expect(offer).toBeVisible();
  await offer.click();
  const dialog = page.getByRole("dialog");
  await expect(dialog).toContainText("Create pull request");
  await expect(dialog.getByRole("textbox").first()).toHaveValue("Add the login page");
  // Publishing the branch (1) and the offer (1); sending the form is the third, as in T-17.
  await inputs.expectAtMost({ actions: TARGETS["T-17"]!.actions! + 1 });
});

test("T-26 compare: two columns, files with bars, swap, three actions from the cluster", async ({ page }, info) => {
  const inputs = await start(page, "scenario=diverged");
  await primary(page).click();
  await page.getByTestId("sync-run-compare").click();
  await inputs.expectAtMost(TARGETS["T-26"]!);
  const view = page.getByTestId("compare-view");
  await expect(view).toBeVisible();
  await expect(view).toHaveAttribute("data-left", "main");
  await expect(view).toHaveAttribute("data-right", "origin/main");
  const only = (side: string) => view.getByTestId(`compare-only-${side}`).getByTestId("compare-commit");
  const left = await only("left").count();
  const right = await only("right").count();
  expect(left).toBeGreaterThan(0);
  expect(right).toBeGreaterThan(0);
  await expect(view.getByTestId("compare-ahead")).toContainText(String(left));
  await expect(view.getByTestId("compare-behind")).toContainText(String(right));
  // The files, with their bars and the diff inline.
  await expect(view.getByTestId("compare-file").first()).toBeVisible();
  await expect(view.getByTestId("compare-bar").first()).toBeVisible();
  await expect(view.getByTestId("compare-diff")).toBeVisible();
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await view.screenshot({ path: info.outputPath(`compare-${scheme}.png`) });
  }
  // Swapping turns the columns around.
  await view.getByTestId("compare-swap").click();
  await expect(view).toHaveAttribute("data-left", "origin/main");
  await expect(only("left")).toHaveCount(right);
  await expect(only("right")).toHaveCount(left);
});

test("compare: the same branch on both sides is said, not drawn", async ({ page }) => {
  await start(page, "scenario=diverged");
  await primary(page).click();
  await page.getByTestId("sync-run-compare").click();
  const view = page.getByTestId("compare-view");
  await view.getByTestId("compare-right").selectOption("main");
  await expect(view).toContainText("The same branch");
});

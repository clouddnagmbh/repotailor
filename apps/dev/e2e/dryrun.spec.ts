// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 2, gate point C-5: "Try first…" on the rewriting actions opens the dry run's preview with
// the result graph and the diff of a file; "Discard" leaves the repository as it was, "Accept"
// applies it. On the mock backend (`showcase`: main is two commits ahead of origin/main and has
// local changes, so a reset that keeps them works).

import { expect, test, type Page } from "@playwright/test";

const preview = (page: Page) => page.getByTestId("dryrun-view");
const graphRow = (page: Page, summary: string) => page.getByTestId("graph-row").filter({ hasText: summary });

async function tryReset(page: Page) {
  await page.goto("/?open=1");
  await page.getByTestId("git-tool-graph").click();
  await graphRow(page, "Extend the library").first().click({ button: "right" });
  await page.getByRole("menuitem", { name: "Try resetting here first…" }).click();
  await expect(preview(page)).toBeVisible();
}

test("C-5 try first shows the result graph and the diff, discard changes nothing", async ({ page }) => {
  await tryReset(page);
  const view = preview(page);
  await expect(page.getByTestId("dryrun-refs")).toContainText("main:");
  // The graph afterwards: main is on "Extend the library", no longer on the newest commit.
  const graph = page.getByTestId("dryrun-graph");
  await expect(graph.getByTestId("graph-row").filter({ hasText: "Extend the library" })).toContainText("main");
  await expect(graph.getByTestId("graph-row").filter({ hasText: "Say what the old notes are" })).not.toContainText("main");
  // The files with their diff.
  const files = page.getByTestId("dryrun-file");
  expect(await files.count()).toBeGreaterThan(0);
  await files.first().click();
  await expect(page.getByTestId("dryrun-diff").getByTestId("graph-hunk").first()).toBeVisible();
  await expect(view).toContainText("nothing in the repository has changed yet");

  await page.getByTestId("dryrun-discard").click();
  await expect(view).toHaveCount(0);
  await page.getByTestId("git-tool-graph").click();
  await expect(graphRow(page, "Say what the old notes are")).toContainText("main");
});

test("C-5 accepting the dry run applies it", async ({ page }) => {
  await tryReset(page);
  await expect(page.getByTestId("dryrun-graph").getByTestId("graph-row").first()).toBeVisible();
  await page.getByTestId("dryrun-accept").click();
  await expect(preview(page)).toHaveCount(0);
  await page.getByTestId("git-tool-graph").click();
  await expect(graphRow(page, "Extend the library")).toContainText("main");
  await expect(graphRow(page, "Say what the old notes are")).not.toContainText("main");
});

test("C-5 the commit form offers to try the commit first", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await page.getByTestId("git-message").fill("Try it");
  await page.getByTestId("git-form-actions").getByRole("button", { name: "More commit message actions" }).click();
  await page.getByRole("menuitem", { name: "Try the commit first…" }).click();
  await expect(preview(page)).toBeVisible();
  await expect(page.getByTestId("dryrun-summary")).not.toHaveText("Trying it in memory…");
  await expect(page.getByTestId("dryrun-graph").getByTestId("graph-row").filter({ hasText: "Try it" })).toHaveCount(1);
  await page.getByTestId("dryrun-discard").click();
  await expect(preview(page)).toHaveCount(0);
});

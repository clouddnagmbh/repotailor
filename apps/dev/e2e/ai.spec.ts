// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 4, strand E, gate point E-7 on the mock (recorded answers, no provider): "Suggest message" in
// the commit form with the preview first, streaming and Cancel; "Explain" on a commit and on the
// working copy; the AI page in the settings; AI off for a repository. The mock follows the rules of
// `gt_app::ai` (tests/ai.rs holds them for the real core).

import { expect, test, type Page } from "@playwright/test";

const suggest = {
  click: async (page: Page) => {
    await page.getByTestId("git-form-actions").getByRole("button", { name: "More commit message actions" }).click();
    await page.getByRole("menuitem", { name: "Suggest message" }).click();
  },
};
const task = (page: Page) => page.getByTestId("ai-task");

test("E-7 suggest a message: the preview comes first, the answer streams, nothing is committed until the user does", async ({ page }) => {
  await page.goto("/?open=1&identity=1&ai=configured");
  await expect(page.getByTestId("git-file")).toHaveCount(3);
  const rows = await page.getByTestId("git-log-row").count();
  await suggest.click(page);

  await expect(task(page)).toHaveAttribute("data-state", "preview");
  await expect(page.getByTestId("ai-preview-target")).toContainText("api.anthropic.com");
  await expect(page.getByTestId("ai-preview-masked")).toBeVisible();
  await page.getByTestId("ai-preview-send").click();
  await expect(page.getByTestId("ai-result")).toContainText("docs: describe the project in the README");
  await expect(page.getByTestId("git-message")).toHaveValue("");
  await page.getByTestId("ai-use").click();
  await expect(task(page)).toHaveCount(0);
  await expect(page.getByTestId("git-message")).toHaveValue(/^docs: describe the project in the README\n\nThe README now says/);
  await expect(page.getByTestId("git-log-row")).toHaveCount(rows);

  // Confirmed once: the next call goes out without the preview.
  await page.getByTestId("git-message").fill("");
  await suggest.click(page);
  await expect(page.getByTestId("ai-preview")).toHaveCount(0);
  await expect(page.getByTestId("ai-result")).toBeVisible();
});

test("E-7 the answer can be stopped while it streams", async ({ page }) => {
  await page.goto("/?open=1&identity=1&ai=configured");
  await suggest.click(page);
  await page.getByTestId("ai-preview-send").click();
  await expect(page.getByTestId("ai-stream")).toContainText("docs");
  await page.getByTestId("ai-task-cancel").click();
  await expect(page.getByTestId("ai-error")).toContainText("Cancelled. Nothing was changed.");
  await expect(page.getByTestId("git-message")).toHaveValue("");
});

test("E-7 explain a commit from the graph", async ({ page }) => {
  await page.goto("/?open=1&identity=1&ai=configured");
  await page.getByTestId("git-tool-graph").click();
  await expect(page.getByTestId("graph-row").first()).toBeVisible();
  await page.getByTestId("graph-row").first().click({ button: "right" });
  await page.getByRole("menuitem", { name: "Explain commit" }).click();
  await page.getByTestId("ai-preview-send").click();
  await expect(page.getByTestId("ai-result")).toContainText("makes the README describe the project");
  await page.getByTestId("ai-close").click();
  await expect(task(page)).toHaveCount(0);
});

test("E-7 without a provider AI is off and says how to set it up", async ({ page }) => {
  await page.goto("/?open=1&identity=1");
  await suggest.click(page);
  await expect(task(page)).toHaveAttribute("data-state", "setup");
  await expect(page.getByTestId("ai-not-set-up")).toContainText("no AI of its own");
  await page.getByTestId("ai-setup").click();
  await expect(page.getByTestId("ai-add-profile")).toBeVisible();
});

test("E-7 off for this repository: nothing is sent, and it can be turned on again", async ({ page }) => {
  await page.goto("/?open=1&identity=1&ai=off");
  await suggest.click(page);
  await expect(task(page)).toHaveAttribute("data-state", "off");
  await page.getByTestId("ai-turn-on").click();
  await expect(task(page)).toHaveAttribute("data-state", "preview");
});

test("E-7 the AI page lists the providers and opens the kit's dialog", async ({ page }) => {
  await page.goto("/?open=1#settings/ai");
  await expect(page.getByTestId("settings-page-ai")).toBeVisible();
  await expect(page.getByTestId("ai-status")).toContainText("AI is off");
  await page.getByTestId("ai-configure").click();
  await expect(page.getByTestId("ai-add-profile")).toBeVisible();
});

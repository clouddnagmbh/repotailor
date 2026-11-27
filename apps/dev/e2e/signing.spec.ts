// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 1, gate point D-5: signature badges in the graph and the commit details, on the mock (its
// `verify` gives the demo states in graph order: valid, not trusted, invalid, unknown key, not
// signed). The graph shows a summary hint and offers the signatures view with a badge per
// commit; the commit details carry the badge, which opens the details.

import { expect, test } from "@playwright/test";

test("D-5 signature badges in the graph and the commit details", async ({ page }) => {
  await page.goto("/?open=1");
  await page.getByTestId("git-tool-graph").click();
  await expect(page.getByTestId("graph-row").first()).toBeVisible();

  // The graph's hint sums up the newest commits and leads to the signatures view.
  const hint = page.locator('[data-testid="extension-git-hint"][data-view="graph"]');
  await expect(hint).toContainText("do not match");
  await hint.getByRole("button", { name: "Show signatures" }).click();
  const view = page.locator('[data-testid="git-extension-view"][data-view="signing/signatures"]');
  await expect(view).toBeVisible();
  const rows = view.getByTestId("signature-row");
  await expect(rows.first()).toHaveAttribute("data-state", "good");
  const states: [string, string][] = [
    ["good", "Valid signature"],
    ["untrusted", "Signed, not trusted"],
    ["bad", "Invalid signature"],
    ["unknown-key", "Unknown key"],
    ["unsigned", "Not signed"],
  ];
  for (const [state, label] of states) {
    const row = rows.and(page.locator(`[data-state="${state}"]`)).first();
    await expect(row.getByTestId("signature-badge")).toHaveText(label);
  }

  // A row opens the details: who signed, with which key.
  await rows.first().click();
  const details = page.getByTestId("signature-details");
  await expect(details).toHaveAttribute("data-state", "good");
  await expect(details.getByTestId("signature-signer")).toHaveText("ada@example.com");
  await expect(details.getByTestId("signature-key")).toContainText("SHA256:");
  await page.getByRole("button", { name: "Close" }).last().click();
  await expect(details).toHaveCount(0);

  // The commit details carry the badge of their commit.
  await page.getByTestId("git-tool-graph").click();
  await page.getByTestId("graph-row").first().click();
  const commit = page.getByTestId("graph-details");
  await expect(commit.getByRole("button", { name: "Valid signature" })).toBeVisible();
  await page.getByTestId("graph-row").nth(2).click();
  await expect(commit.getByRole("button", { name: "Invalid signature" })).toBeVisible();
  await commit.getByRole("button", { name: "Invalid signature" }).click();
  await expect(page.getByTestId("signature-details")).toHaveAttribute("data-state", "bad");
  await expect(page.getByTestId("signature-details")).toContainText("does not match this commit");
});

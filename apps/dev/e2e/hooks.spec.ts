// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, gate point F-4 on the mock: the output of a running hook arrives line by line while the
// interface stays usable, a hanging hook can be stopped, the last runs are kept with their
// output.

import { expect, test } from "@playwright/test";

const action = (id: string) => ({ attr: `[data-testid="extension-action"][data-action="hooks/${id}"]` });

test("F-4 live output of a hanging hook, stop it, the interface stays usable", async ({ page }) => {
  await page.goto("/?open=1&hooks=hang");
  const open = page.locator(action("output").attr);
  await expect(open).toBeVisible();
  await expect(open).toContainText("pre-commit is running");
  await open.click();
  const view = page.locator('[data-testid="git-extension-view"][data-view="hooks/output"]');
  const run = view.getByTestId("hook-run");
  await expect(run).toHaveAttribute("data-state", "running");
  const output = run.getByTestId("hook-output");
  await expect(output).toContainText("checking file 1");
  await expect(output).toContainText("checking file 3");
  // The view keeps taking lines while the page stays usable.
  const before = (await output.textContent())?.split("\n").length ?? 0;
  await expect.poll(async () => (await output.textContent())?.split("\n").length ?? 0).toBeGreaterThan(before);
  await run.getByTestId("hook-cancel").click();
  await expect(run).toHaveAttribute("data-state", "cancelled");
});

test("F-4 the last runs keep their output", async ({ page }) => {
  await page.goto("/?open=1&hooks=demo");
  const open = page.locator(action("output").attr);
  await expect(open).toBeVisible();
  await open.click();
  const view = page.locator('[data-testid="git-extension-view"][data-view="hooks/output"]');
  const runs = view.getByTestId("hook-run");
  await expect(runs).toHaveCount(2);
  const failed = runs.and(page.locator('[data-hook="pre-push"]'));
  await expect(failed).toHaveAttribute("data-state", "failed");
  await expect(failed.getByTestId("hook-output")).toHaveCount(0);
  await failed.getByTestId("hook-toggle").click();
  await expect(failed.getByTestId("hook-output")).toContainText("tests: 3 failed");
  await expect(runs.and(page.locator('[data-hook="pre-commit"]'))).toHaveAttribute("data-state", "passed");
});

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, gate point G-6 on the mock backend: the diff of a data file has a "Standard / Structure"
// switch (the plugin's tree of added, removed, changed and moved nodes, with "ignore formatting"),
// a failing plugin falls back to the line diff with a notice, and the plugins page lists the
// bundled plugins and switches them off.

import { expect, test, type Page } from "@playwright/test";

/** The synthetic history of the kit's mock lists `/openapi.yaml` among the files of its second commit. */
async function openYamlDiff(page: Page, query = "open=1") {
  await page.goto(`/?${query}&graph=40`);
  await page.getByTestId("place-history").click();
  // The second commit of the synthetic history lists /openapi.yaml (its files follow from its id).
  await page.getByTestId("graph-row").nth(1).click();
  await page.getByTestId("graph-file").and(page.locator('[data-path="/openapi.yaml"]')).click();
}

test("G-6 the diff of a YAML file switches from lines to structure and back", async ({ page }) => {
  await openYamlDiff(page);
  const picker = page.getByTestId("editor-picker").and(page.locator('[data-kind="diff"]'));
  await expect(picker).toBeVisible();
  await picker.getByTestId("editor-extension").click();
  const view = page.getByTestId("structure-diff");
  await expect(view).toBeVisible();
  const changes = (c: string) => view.locator(`[data-testid="structure-node"][data-change="${c}"]`);
  await expect(changes("added")).toHaveCount(1);
  await expect(changes("changed")).toHaveCount(1);
  await expect(changes("moved")).toHaveCount(1);
  await expect(changes("removed")).toHaveCount(1);
  // Layout-only changes are hidden by default and shown on request.
  await expect(changes("reformatted")).toHaveCount(0);
  await page.getByTestId("structure-ignore-formatting").uncheck();
  await expect(changes("reformatted")).toHaveCount(1);
  // Back to the line diff.
  await picker.getByTestId("editor-builtin").click();
  await expect(view).toHaveCount(0);
});

test("G-6 a failing plugin shows its reason and the line diff stays one click away", async ({ page }) => {
  await openYamlDiff(page, "open=1&plugins=broken");
  await page.getByTestId("editor-picker").getByTestId("editor-extension").click();
  await expect(page.getByTestId("structure-fallback")).toContainText("ran out of fuel");
  await page.getByRole("button", { name: "Show lines" }).click();
  await expect(page.getByTestId("structure-diff")).toHaveCount(0);
});

test("G-6 the plugins page lists the bundled plugins and switches one off", async ({ page }) => {
  await page.goto("/?open=1#settings/plugins");
  const structure = page.locator('[data-testid="plugin"][data-plugin="structure"]');
  await expect(structure).toBeVisible();
  await expect(page.locator('[data-testid="plugin"][data-plugin="lockfile"]')).toContainText("Cargo.lock");
  const box = structure.getByRole("checkbox");
  await expect(box).toBeChecked();
  await box.uncheck();
  await expect(box).not.toBeChecked();
  // A built-in plugin has no Remove.
  await expect(structure.getByRole("button", { name: "Remove" })).toHaveCount(0);
});

test("the daily changes view offers the structure diff of a changed data file, too", async ({ page }) => {
  await page.goto("/?open=1&identity=1&scenario=clean");
  await page.evaluate(async () => {
    const w = window as unknown as {
      rptMock: { git: { localCommit(f: Record<string, string>, m: string, a: string): string; writeWork(p: string, s: string): void } };
      rptApp: { reload(): Promise<void> | void };
    };
    w.rptMock.git.localCommit({ "config.json": '{ "name": "demo", "port": 8080 }\n' }, "Add the config", "Ada Lovelace");
    w.rptMock.git.writeWork("config.json", '{ "name": "demo", "port": 9090, "debug": true }\n');
    await w.rptApp.reload();
  });
  await expect(page.getByTestId("changes-workspace")).toBeVisible();
  await page.getByTestId("changes-workspace").getByText("config.json").first().click();
  const picker = page.getByTestId("inline-diff").getByTestId("editor-picker");
  await expect(picker).toBeVisible();
  await picker.getByTestId("editor-extension").click();
  await expect(page.getByTestId("structure-diff")).toBeVisible();
  // Back to the own diff, with its line checkboxes.
  await picker.getByTestId("editor-builtin").click();
  await expect(page.getByTestId("structure-diff")).toHaveCount(0);
  await expect(page.getByTestId("diff-unstaged")).toBeVisible();
});

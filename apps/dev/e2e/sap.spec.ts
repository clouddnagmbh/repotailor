// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 4, gate point G-6 on the mock backend: the bundled `sap` plugin is listed first with its
// four differs and can be switched off. The kit's mock history has no SAP files, so which differ
// a SAP file gets (the specific one first, the line view one click away) is checked on the mock
// backend in `apps/ui/src/commands/mock/plugins.test.ts` and by hand on real repositories.

import { expect, test } from "@playwright/test";

test("G-6 the plugins page lists the sap plugin first, with its four differs", async ({ page }) => {
  await page.goto("/?open=1#settings/plugins");
  const plugins = page.getByTestId("plugin");
  await expect(plugins.first()).toHaveAttribute("data-plugin", "sap");
  const sap = page.locator('[data-testid="plugin"][data-plugin="sap"]');
  for (const pattern of ["*.cds", "*.view.xml", "i18n*.properties", "*.abap"]) {
    await expect(sap).toContainText(pattern);
  }
  await expect(sap.getByRole("button", { name: "Remove" })).toHaveCount(0);
});

test("G-6 the sap plugin can be switched off and on again", async ({ page }) => {
  await page.goto("/?open=1#settings/plugins");
  const box = page.locator('[data-testid="plugin"][data-plugin="sap"]').getByRole("checkbox");
  await expect(box).toBeChecked();
  await box.uncheck();
  await expect(box).not.toBeChecked();
  await box.check();
  await expect(box).toBeChecked();
});

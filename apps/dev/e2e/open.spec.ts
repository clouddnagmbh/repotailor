// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 7, strand D, gate point D-1 on the mock backend: `repotailor://open` opens or activates the
// tab, `repotailor://clone` fills the clone dialog and never clones without the button. The link
// check and the queue are tested in Rust (`cargo test -p rpt-app --test open`, `-p rpt-desktop
// --test open`); here the window's side: a link queued before the window listens, and one that
// arrives while it runs (`window.rptOpenLink`).

import { expect, test, type Page } from "@playwright/test";

const tabs = (page: Page) => page.getByRole("tablist", { name: "Repositories" }).getByRole("tab");
const link = (url: string) => `/?open=1&link=${encodeURIComponent(url)}`;
const deliver = (page: Page, url: string) =>
  page.evaluate((u) => (window as unknown as { rptOpenLink: (u: string) => void }).rptOpenLink(u), url);

test("an open link from the start of the app opens the folder as a tab", async ({ page }) => {
  await page.goto(link("repotailor://open?path=%2FUsers%2Fdev%2Fsrc%2Frequesttailor"));
  await expect(tabs(page)).toHaveCount(2);
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("requesttailor");
});

test("an open link for a folder that is already a tab activates it, no second tab", async ({ page }) => {
  await page.goto("/?open=2");
  await expect(tabs(page)).toHaveCount(2);
  await deliver(page, "repotailor://open?path=%2FUsers%2Fdev%2Fsrc%2Frepotailor");
  await expect(tabs(page)).toHaveCount(2);
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("repotailor");
});

test("a folder inside a working tree opens that working tree", async ({ page }) => {
  await page.goto("/?open=1");
  await deliver(page, "repotailor://open?path=%2FUsers%2Fdev%2Fsrc%2Frequesttailor%2Fcrates");
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("requesttailor");
});

test("a folder that is no working tree shows a plain message and changes no tab", async ({ page }) => {
  await page.goto("/?open=1");
  await deliver(page, "repotailor://open?path=%2Ftmp%2Fplain");
  await expect(page.getByText(/not inside a Git working tree/)).toBeVisible();
  await expect(tabs(page)).toHaveCount(1);
});

test("a clone link fills the dialog and clones nothing until the user confirms", async ({ page }) => {
  await page.goto(link("repotailor://clone?url=git%40github.com%3Aacme%2Forders.git"));
  const dialog = page.getByRole("dialog", { name: "Clone repository" });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByLabel("Address")).toHaveValue("git@github.com:acme/orders.git");
  await expect(dialog.getByLabel("Clone into")).toHaveValue("");
  // Nothing happened yet.
  await expect(tabs(page)).toHaveCount(1);
  await page.waitForTimeout(300);
  await expect(tabs(page)).toHaveCount(1);
  await dialog.getByRole("button", { name: "Clone", exact: true }).click();
  await expect(dialog).toHaveCount(0);
  await expect(tabs(page)).toHaveCount(2);
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("orders");
});

test("cancelling the clone dialog from a link leaves everything as it was", async ({ page }) => {
  await page.goto("/?open=1");
  await deliver(page, "repotailor://clone?url=https%3A%2F%2Fgithub.com%2Facme%2Forders.git");
  const dialog = page.getByRole("dialog", { name: "Clone repository" });
  await expect(dialog.getByLabel("Address")).toHaveValue("https://github.com/acme/orders.git");
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(tabs(page)).toHaveCount(1);
});

test("a clone link with credentials or another scheme is refused before it reaches the window", async ({ page }) => {
  await page.goto("/?open=1");
  for (const bad of [
    "repotailor://clone?url=https%3A%2F%2Fu%3Ap%40github.com%2Fa%2Fb.git",
    "repotailor://clone?url=file%3A%2F%2F%2Fetc",
  ]) {
    await expect(deliver(page, bad)).rejects.toThrow(/credentials|https:\/\//);
  }
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(tabs(page)).toHaveCount(1);
});

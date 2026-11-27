// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 1, strand C, gate point C-5 on the mock backend: cloning and creating a repository from
// the dialogs; the result is a tab. (The real clone is tested in `cargo test -p gt-app --test
// workspace`; HTTPS and SSH against real hosts are shown by hand.)

import { expect, test, type Page } from "@playwright/test";

const tabs = (page: Page) => page.getByRole("tablist", { name: "Repositories" }).getByRole("tab");

test("clone: address in, a new active tab out, named after the address", async ({ page }) => {
  await page.goto("/?open=1");
  await page.getByRole("button", { name: "Clone repository" }).click();
  const dialog = page.getByRole("dialog", { name: "Clone repository" });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Clone", exact: true })).toBeDisabled();
  await dialog.getByLabel("Address").fill("git@github.com:acme/orders.git");
  await dialog.getByRole("button", { name: "Clone", exact: true }).click();
  await expect(dialog).toHaveCount(0);
  await expect(tabs(page)).toHaveCount(2);
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("orders");
  await expect(page.getByRole("navigation", { name: "Repository" })).toContainText("~/src/orders");
});

test("clone: folder name and parent are honoured", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Clone repository…" }).click();
  const dialog = page.getByRole("dialog", { name: "Clone repository" });
  await dialog.getByLabel("Address").fill("https://github.com/acme/orders.git");
  await dialog.getByLabel("Clone into").fill("/Users/dev/work");
  await dialog.getByLabel("Folder name").fill("orders-api");
  await dialog.getByRole("button", { name: "Clone", exact: true }).click();
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("orders-api");
  await expect(page.getByRole("navigation", { name: "Repository" })).toContainText("~/work/orders-api");
});

test("clone: a failure stays in the dialog in plain words and adds no tab", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Clone repository…" }).click();
  const dialog = page.getByRole("dialog", { name: "Clone repository" });
  await dialog.getByLabel("Address").fill("https://nowhere.invalid/x.git");
  await dialog.getByRole("button", { name: "Clone", exact: true }).click();
  await expect(dialog.getByRole("alert")).toContainText("could not resolve host");
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(tabs(page)).toHaveCount(0);
  await expect(page.getByTestId("empty-state")).toBeVisible();
});

test("init: creates a repository and opens it as a tab", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Create repository…" }).click();
  await expect(tabs(page)).toHaveCount(1);
  await expect(page.getByTestId("repository-view")).toHaveAccessibleName("new-repository");
});

test("clone and init are also in the quick switcher", async ({ page }) => {
  const mod = process.platform === "darwin" ? "Meta" : "Control";
  await page.goto("/?open=1");
  await page.keyboard.press(`${mod}+p`);
  await page.keyboard.type("create");
  await page.keyboard.press("Enter");
  await expect(tabs(page)).toHaveCount(2);
  await page.keyboard.press(`${mod}+p`);
  await page.keyboard.type("clone");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "Clone repository" })).toBeVisible();
});

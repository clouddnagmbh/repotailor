// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, gate point H-3: the "Git hosts" settings page and a pull request on every kind of host,
// on the mock. The mock's origin is on a host the app does not know; listing it as a Bitbucket,
// Azure DevOps or Gitea host makes "Create pull request" work there, with the token kept apart
// from the list.

import { expect, test } from "@playwright/test";

const HOST = "git.example.com";

async function addHost(page: import("@playwright/test").Page, kind: string, api: string) {
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("navigation", { name: "Settings pages" }).getByRole("button", { name: "Git hosts" }).click();
  const form = page.getByRole("form", { name: "Add a Git host" });
  await form.getByLabel("Host").fill(HOST);
  await form.getByLabel("Kind").selectOption(kind);
  await form.getByLabel("API address").fill(api);
  await form.getByRole("button", { name: "Add host" }).click();
}

test("the hosts page lists, adds, keeps a token apart and removes a host", async ({ page }) => {
  await page.goto("/?open=1#settings/hosts");
  const pageEl = page.getByTestId("hosts-page");
  await expect(pageEl).toBeVisible();
  await expect(pageEl.getByText("No self-hosted hosts yet.")).toBeVisible();

  // A bad entry is refused with a reason and changes nothing.
  const form = page.getByRole("form", { name: "Add a Git host" });
  await form.getByLabel("Host").fill("git.example.com");
  await form.getByLabel("API address").fill("ftp://nope");
  await form.getByRole("button", { name: "Add host" }).click();
  await expect(page.getByRole("alert")).toContainText("must start with https://");

  await form.getByLabel("API address").fill("https://git.example.com/api/v1/");
  await form.getByRole("button", { name: "Add host" }).click();
  const row = page.getByTestId(`host-${HOST}`);
  await expect(row).toContainText("Gitea / Forgejo");
  await expect(row).toContainText("https://git.example.com/api/v1");

  const token = row.getByLabel(`Access token for ${HOST}`);
  await token.fill("a-secret-token-value");
  await row.getByRole("button", { name: "Save token" }).click();
  await expect(row.getByRole("button", { name: "Forget token" })).toBeVisible();
  // The token is never shown again.
  await expect(token).toHaveValue("");
  await expect(page.locator("body")).not.toContainText("a-secret-token-value");
  await row.getByRole("button", { name: "Forget token" }).click();
  await expect(row.getByRole("button", { name: "Forget token" })).toHaveCount(0);

  await row.getByRole("button", { name: `Remove ${HOST}` }).click();
  await expect(row).toHaveCount(0);
  await expect(pageEl.getByText("No self-hosted hosts yet.")).toBeVisible();
});

const KINDS: [string, string][] = [
  ["bitbucket", "https://git.example.com/rest/api/1.0"],
  ["azure", "https://git.example.com/tfs/Main"],
  ["gitea", "https://git.example.com/api/v1"],
];

for (const [kind, api] of KINDS) {
  test(`H-3 a pull request on a ${kind} host`, async ({ page }) => {
    // Without an entry the mock's origin is on no host the app knows.
    await page.goto("/?open=1");
    await page.getByRole("button", { name: "More repository actions" }).click();
    await expect(page.getByRole("menuitem", { name: /^Create pull request/ })).toHaveCount(0);
    await page.keyboard.press("Escape");

    await addHost(page, kind, api);
    await page.getByRole("button", { name: "Done" }).click();
    await page.getByRole("button", { name: "More repository actions" }).click();
    await page.getByRole("menuitem", { name: /^Create pull request/ }).click();
    // No token yet: the token dialog comes first, then the pull-request dialog.
    await page.getByTestId("pull-token-input").fill("mock-token");
    await page.getByTestId("pull-token").getByRole("button", { name: /Save/ }).click();
    await expect(page.getByTestId("new-pull")).toBeVisible();
    await expect(page.getByTestId("new-pull-repo")).toContainText("git.example.com");
    await expect(page.getByTestId("new-pull-no-token")).toHaveCount(0);
    await page.getByTestId("new-pull-head").selectOption("feature/auth");
    await page.getByTestId("new-pull-base").selectOption("main");
    await page.getByTestId("new-pull-title").fill("Add the login");
    await page.getByTestId("new-pull-create").click();
    await expect(page.getByTestId("new-pull-done")).toContainText("Opened pull request");
  });
}

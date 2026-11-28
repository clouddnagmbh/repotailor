// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 1, gate point A-8 on the mock: the steps of SSH key management on the SSH page of the
// settings view, shared by `ssh.spec.ts` and the gate list (`wave1-gate.spec.ts`).

import { expect, type Page } from "@playwright/test";

const key = (page: Page, name: string) => page.locator(`[data-testid="ssh-key"][data-name="${name}"]`);

export async function openSshSettings(page: Page): Promise<void> {
  await page.goto("/?open=1");
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("navigation", { name: "Settings pages" }).getByRole("button", { name: "SSH" }).click();
  await expect(page.getByTestId("ssh-settings")).toBeVisible();
}

export async function manageKeys(page: Page): Promise<void> {
  await openSshSettings(page);
  const settings = page.getByTestId("ssh-settings");
  await expect(settings.getByTestId("ssh-no-keys")).toBeVisible();
  await expect(settings.getByTestId("ssh-agent")).toHaveText("No agent is running.");

  // Generate: the key appears with its SHA256 fingerprint.
  await settings.getByTestId("ssh-generate-name").fill("id_work");
  await settings.getByTestId("ssh-generate-submit").click();
  await expect(key(page, "id_work")).toBeVisible();
  await expect(key(page, "id_work").getByTestId("ssh-key-fingerprint")).toHaveText(/^SHA256:[A-Za-z0-9+/]{43}$/);
  const fingerprint = await key(page, "id_work").getByTestId("ssh-key-fingerprint").textContent();

  // A taken name is refused in plain words, nothing is overwritten.
  await settings.getByTestId("ssh-generate-submit").click();
  await expect(settings.getByTestId("ssh-error")).toContainText("already exists");
  await expect(page.locator('[data-testid="ssh-key"]')).toHaveCount(1);

  // Import a key file by path.
  await settings.getByTestId("ssh-import-path").fill("/Users/demo/old-laptop/laptop_key");
  await settings.getByTestId("ssh-import-submit").click();
  await expect(key(page, "laptop_key")).toBeVisible();

  // Delete goes to the trash; restore brings the same key back.
  await key(page, "id_work").getByTestId("ssh-key-delete").click();
  await expect(key(page, "id_work")).toHaveCount(0);
  const trashed = page.locator('[data-testid="ssh-trash-key"][data-name="id_work"]');
  await expect(trashed).toBeVisible();
  await trashed.getByTestId("ssh-key-restore").click();
  await expect(key(page, "id_work").getByTestId("ssh-key-fingerprint")).toHaveText(fingerprint ?? "");
  await expect(trashed).toHaveCount(0);
}

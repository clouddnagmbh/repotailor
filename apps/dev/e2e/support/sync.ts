// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8 (integration): the way into a conflicting pull on the mock now that the sync cluster
// in the context bar replaced the panel's menu. The mock learns about the incoming commit with
// a fetch; the branch is then diverged, so the cluster's main button opens the picture and
// "Merge" runs the pull.

import { expect, type Page } from "@playwright/test";

/** Fetches (the mock reveals what is incoming) and waits for the diverged state. */
export async function fetchIncoming(page: Page) {
  await page.getByTestId("sync-fetch").click();
  await expect(page.getByTestId("sync-cluster")).toHaveAttribute("data-state", "diverged");
}

/** The two inputs after the fetch: "Resolve…" and "Merge". */
export async function mergeIncoming(page: Page) {
  await page.getByTestId("sync-primary").click();
  await page.getByTestId("sync-run-merge").click();
}

export async function pullIntoConflict(page: Page) {
  await fetchIncoming(page);
  await mergeIncoming(page);
}

/** `git pull` from the keyboard (⌘/Ctrl+Alt+↓): on a diverged branch it merges like Git, one key. */
export async function pullByKey(page: Page) {
  await page.keyboard.press(`${process.platform === "darwin" ? "Meta" : "Control"}+Alt+ArrowDown`);
}

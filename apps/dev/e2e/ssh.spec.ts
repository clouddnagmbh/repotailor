// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 1, gate point A-8 on the mock: SSH key management on the settings view's SSH page:
// generate (with fingerprint), import, delete only through the trash, restore.

import { test } from "@playwright/test";

import { manageKeys } from "./ssh";

test("ssh keys: generate, import, fingerprint, delete through the trash", async ({ page }) => {
  await manageKeys(page);
});

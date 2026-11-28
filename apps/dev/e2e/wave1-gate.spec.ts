// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Acceptance tests of wave 1 for the user interface (docs/wellen/welle-1.md), written before the
// code (work rule 3). Each is skipped and named after its gate point; the strand that builds the
// feature turns `test.skip` into `test` and fills the body in the same commit.

import { test } from "@playwright/test";

import { manageKeys } from "./ssh";

test.describe("wave 1 gate", () => {
  test("A-8 ssh keys: generate, import, fingerprint, delete through the trash", async ({ page }) => {
    await manageKeys(page);
  });
});

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Acceptance tests of wave 4 for the user interface (docs/wellen/welle-4.md), written before the
// code (work rule 3). Each is skipped and named after its gate point; the strand that builds the
// feature moves it into its own spec (gitcmd, maintenance, practice, team, ai, sap) and deletes
// the line here in the same commit.

import { test } from "@playwright/test";

test.describe("wave 4 gate", () => {
  test.skip("A-7 paste a Git command: explanation, plan or dry run, run, then ⌘/Ctrl+Z", async () => {});
  test.skip("B-5 repository maintenance: branches, large files, health, cleanup with undo", async () => {});
  test.skip("C-4 practice: first-commit and merge-conflict played through", async () => {});
  test.skip("D-7 team rules page and violations in the commit form", async () => {});
  test.skip("E-7 suggest a commit message, explain a commit, preview dialog, AI page", async () => {});
  test.skip("G-6 SAP files show the structure diff by default", async () => {});
});

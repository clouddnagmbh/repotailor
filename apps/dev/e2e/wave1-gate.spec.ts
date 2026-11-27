// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Acceptance tests of wave 1 for the user interface (docs/wellen/welle-1.md), written before the
// code (work rule 3). Each is skipped and named after its gate point; the strand that builds the
// feature turns `test.skip` into `test` and fills the body in the same commit.

import { test } from "@playwright/test";

test.describe("wave 1 gate", () => {
  test.skip("A-8 ssh keys: generate, import, fingerprint, delete through the trash", async () => {});
  test.skip("B-2 staging view shows both sides of a partly staged file; space and arrows select", async () => {});
  test.skip("B-3 without staging is the default; the commit button commits the chosen files", async () => {});
  test.skip("C-2 sidebar lists branches, remotes, tags, stashes and worktrees", async () => {});
  test.skip("C-3 quick switcher (Cmd/Ctrl+P) filters open and recent repositories", async () => {});
  test.skip("C-5 clone and init from the dialog end in a new tab", async () => {});
  test.skip("C-6 the settings view shows the pages of pages.ts; empty is not broken", async () => {});
  test.skip("D-5 signature badges in the graph and the commit details", async () => {});
  test.skip("E-5 a missing identity is asked for instead of guessed", async () => {});
  test.skip("E-6 the commit form shows who commits and lets the user switch for this commit", async () => {});
  test.skip("F-2 commit form: message, template, conventional commit helper, amend", async () => {});
  test.skip("F-5 a pull with a conflict leads to the conflict view; the commit ends the merge", async () => {});
  test.skip("F-8 commit_keystrokes: at most three keys from app start to a commit", async () => {});
});

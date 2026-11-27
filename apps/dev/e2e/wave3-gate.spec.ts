// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Acceptance tests of wave 3 for the user interface (docs/wellen/welle-3.md), written before the
// code (work rule 3). Each is skipped and named after its gate point; the strand that builds the
// feature moves it into its own spec (rebase, lease, stacks, submodules, lfs, hooks, structure,
// hosts) and deletes the line here in the same commit.

import { test } from "@playwright/test";

test.describe("wave 3 gate", () => {
  test.skip("A-9 rebase editor, progress banner, drag and drop in the graph, then ⌘/Ctrl+Z", async () => {});
  test.skip("B-6 refused push after a rebase offers force push with lease; protected branches page", async () => {});
  test.skip("C-6 stack view, new branch on the stack, restack with dry run, push the stack, PR chain; git-flow", async () => {});
  test.skip("D-4 submodules in the sidebar, open one as a tab, commit the new pointer", async () => {});
  test.skip("E-6 LFS view, download, track and untrack, progress in the status bar", async () => {});
  test.skip("F-4 hook output live, last runs, cancel a hanging hook", async () => {});
  test.skip("G-6 Lines / Structure switch, plugins page", async () => {});
  test.skip("H-3 hosts page; create a pull request on every host", async () => {});
});

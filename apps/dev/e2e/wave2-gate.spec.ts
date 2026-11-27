// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Acceptance tests of wave 2 for the user interface (docs/wellen/welle-2.md), written before the
// code (work rule 3). Each is skipped and named after its gate point; the strand that builds the
// feature moves it into its own spec (timemachine, undo, dryrun, radar, parking, rescue) and
// deletes the line here in the same commit.

import { test } from "@playwright/test";

test.describe("wave 2 gate", () => {
  test.skip("A-7 time machine settings: interval, retention, size limit, on/off", async () => {});
  test.skip("A-8 timeline with slider: preview of a point, restore, hint after a crash", async () => {});
  test.skip("B-6 ⌘/Ctrl+Z undoes, ⇧⌘Z/Ctrl+Shift+Z redoes, not inside text fields; the Undo hint; a stale reason", async () => {});
  test.skip("C-5 try first: dry run with result graph and diff, accept and discard", async () => {});
  test.skip("D-5 radar hint in the panel, file list, jump to the merge dry run", async () => {});
  test.skip("E-5 parked changes listed, brought back, dropped", async () => {});
  test.skip("F-5 push stopped by a finding, rescue wizard", async () => {});
});

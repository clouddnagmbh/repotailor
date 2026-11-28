// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Acceptance points of wave 8 for the window (docs/wellen/welle-8.md, section 14), written before
// the code (work rule 3). Each is skipped and named after its gate point; the strand that builds
// the feature moves the body into the spec the strand's file row names (`w8-shell`, `w8-palette`,
// `w8-branches`, `w8-changes`, `w8-graph`, `w8-sync`, `w8-viz`, `w8-ai`) and deletes the line
// here in the same commit. The click budget of every task of the table (W8-1) is counted with
// `support/input-count.ts`; its targets are `TARGETS` there. The Rust points live in
// `crates/gt-app/tests/wave8_gate.rs`.

import { test } from "@playwright/test";

test.describe("wave 8 gate", () => {
  test.skip("W8-1 click budget: every task of table 12 stays within its target (input-count)", () => {});
});

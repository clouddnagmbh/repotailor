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
  test.skip("W8-2 zones: the main area is never empty; the sidebar has no form; no modal for diffs", () => {});
  test.skip("W8-3 palette: ⌘K finds every action of every extension; history, modes, shortcuts shown", () => {});
  test.skip("W8-4 branch switcher: order, local and remote search, parked, one-step remote checkout, create", () => {});
  test.skip("W8-5 navigation: ⌘[ ⌘] and mouse buttons, back after closing a view, the repository is never changed", () => {});
  test.skip("W8-6 sync cluster: all six states, plan in the popover, preview, error as a warning, diverged picture", () => {});
  test.skip("W8-7 compare: two columns only-left and only-right, file list, swap", () => {});
  test.skip("W8-8 AI in place: the sparkle streams into the field, consent per target, explain in the inspector, nothing without add-ons", () => {});
  test.skip("W8-9 visualisations: V1 to V15 each render with a text form", () => {});
  test.skip("W8-10 design: screenshots light and dark, own accessibility checks, tab order, reduced motion", () => {});
  test.skip("W8-11 first start: recents, a URL from the clipboard, “Use AI?” off by default", () => {});
});

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { INSPECTOR_WIDTH, LayoutState, SIDEBAR_WIDTH } from "./layout.svelte";

describe("LayoutState", () => {
  it("opens the inspector by itself while something is selected", () => {
    const l = new LayoutState(false);
    expect(l.inspectorOpen).toBe(false);
    l.select({ ref: "refs/heads/main" });
    expect(l.inspectorOpen).toBe(true);
    l.select({});
    expect(l.inspectorOpen).toBe(false);
  });

  it("does not open the inspector for a selection whose view shows the details itself", () => {
    const l = new LayoutState(false);
    l.select({ commit: "abc" }, { reveal: false });
    expect(l.inspectorOpen).toBe(false);
    l.toggleInspector("details");
    expect(l.inspectorOpen).toBe(true);
    const m = new LayoutState(false);
    m.select({ commit: "abc" }, { reveal: false });
    m.select({ ref: "refs/heads/main" });
    expect(m.inspectorOpen).toBe(true);
  });

  it("keeps a choice of the user over the selection", () => {
    const l = new LayoutState(false);
    l.select({ commit: "abc" });
    l.toggleInspector();
    expect(l.inspectorOpen).toBe(false);
    l.toggleInspector("details");
    expect(l.inspectorOpen).toBe(true);
  });

  it("clamps the widths", () => {
    const l = new LayoutState(false);
    l.setSidebarWidth(5000);
    l.setInspectorWidth(1);
    expect(l.sidebarWidth).toBe(SIDEBAR_WIDTH.max);
    expect(l.inspectorWidth).toBe(INSPECTOR_WIDTH.min);
  });

  it("toggles the sidebar", () => {
    const l = new LayoutState(false);
    l.toggleSidebar();
    expect(l.sidebarOpen).toBe(false);
  });
});

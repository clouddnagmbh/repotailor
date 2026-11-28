// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import type { AppState } from "../state/app.svelte";
import { Regions, registerAddons, type InspectorTab, type ToolbarItem } from "./regions";

const app = {} as AppState;
const Stub = (() => {}) as never;
const tool = (id: string, extra: Partial<ToolbarItem> = {}): ToolbarItem => ({ id, placement: "left", title: id, component: Stub, ...extra });

describe("Regions", () => {
  it("lists entries by order, then by registration, and honours `when`", () => {
    const r = new Regions();
    r.register("toolbar", tool("b"));
    r.register("toolbar", tool("a", { order: 10 }));
    r.register("toolbar", tool("c", { when: () => false }));
    r.register("toolbar", tool("d", { when: () => { throw new Error("x"); } }));
    expect(r.entries("toolbar", app).map((e) => e.id)).toEqual(["a", "b"]);
    expect(r.has("toolbar")).toBe(true);
    expect(r.has("inspector")).toBe(false);
  });

  it("refuses a second id in the same region, allows it in another, and unregisters", () => {
    const r = new Regions();
    const off = r.register("toolbar", tool("x"));
    expect(() => r.register("toolbar", tool("x"))).toThrow(/“x” is used twice/);
    r.register("inspector", { id: "x", title: "x", icon: "info", component: Stub });
    let calls = 0;
    r.subscribe(() => calls++);
    off();
    expect(calls).toBe(1);
    expect(r.entries("toolbar", app)).toEqual([]);
  });

  it("registers the add-ons: panels become inspector tabs, nothing registers nothing", () => {
    const empty = new Regions();
    registerAddons(empty, {});
    for (const name of ["toolbar", "inspector", "sidebar", "status", "main", "commit-box", "shortcut", "palette"] as const) expect(empty.has(name)).toBe(false);

    const r = new Regions();
    const tab: InspectorTab = { id: "ask", title: "Ask", icon: "chat", component: Stub };
    registerAddons(r, {
      panels: [{ id: "assistant", title: "Assistant", icon: "sparkle", component: Stub }],
      inspectorTabs: [tab],
      toolbarItems: [tool("t", { placement: "right" })],
      statusItems: [{ id: "s", component: Stub }],
      paletteCommands: [{ id: "p", title: "Do it", run: () => {} }],
    });
    expect(r.entries("inspector", app).map((e) => e.id)).toEqual(["assistant", "ask"]);
    expect(r.entries("toolbar", app)[0]?.placement).toBe("right");
    expect(r.entries("status", app)).toHaveLength(1);
    expect(r.entries("palette", app)).toHaveLength(1);
    expect(() => registerAddons(r, { inspectorTabs: [tab] })).toThrow(/used twice/);
  });
});

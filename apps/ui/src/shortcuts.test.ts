// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { Regions } from "./shell/regions";
import type { AppState } from "./state/app.svelte";
import { SHORTCUTS, dispatchShortcut, matchShortcut, shortcut, shortcutLabel } from "./shortcuts";

const ev = (key: string, m: Partial<Record<"metaKey" | "ctrlKey" | "altKey" | "shiftKey", boolean>> = {}) => ({
  key,
  metaKey: false,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  ...m,
});

describe("the shortcut table", () => {
  it("has unique ids", () => {
    expect(new Set(SHORTCUTS.map((s) => s.id)).size).toBe(SHORTCUTS.length);
  });

  it("matches the platform modifier and nothing else", () => {
    const branch = shortcut("branch-switcher")!;
    expect(matchShortcut(ev("b", { metaKey: true }), true, branch)).toBe(true);
    expect(matchShortcut(ev("b", { ctrlKey: true }), true, branch)).toBe(false);
    expect(matchShortcut(ev("b", { ctrlKey: true }), false, branch)).toBe(true);
    expect(matchShortcut(ev("b", { ctrlKey: true, shiftKey: true }), false, branch)).toBe(false);
    expect(matchShortcut(ev("B", { metaKey: true }), true, branch)).toBe(true);
  });

  it("uses Alt+arrows for back and forward on Windows and the brackets on macOS", () => {
    const back = shortcut("nav-back")!;
    expect(matchShortcut(ev("[", { metaKey: true }), true, back)).toBe(true);
    expect(matchShortcut(ev("ArrowLeft", { altKey: true }), false, back)).toBe(true);
    expect(matchShortcut(ev("ArrowLeft", { altKey: true }), true, back)).toBe(false);
  });

  it("writes labels the way each platform does", () => {
    expect(shortcutLabel("palette", true)).toBe("⌘K");
    expect(shortcutLabel("palette", false)).toBe("Ctrl+K");
    expect(shortcutLabel("fetch", true)).toBe("⇧⌘R");
    expect(shortcutLabel("push", true)).toBe("⌥⌘↑");
    expect(shortcutLabel("push", false)).toBe("Ctrl+Alt+↑");
    expect(shortcutLabel("unknown", true)).toBe("");
  });
});

describe("dispatching a key to the shortcut region", () => {
  const key = (k: string, m: Partial<Record<"metaKey" | "ctrlKey" | "altKey" | "shiftKey", boolean>> = {}, target: unknown = null) => {
    const calls: string[] = [];
    const e = { ...ev(k, m), target, isComposing: false, preventDefault: () => calls.push("prevent"), stopPropagation: () => calls.push("stop") };
    return { e: e as unknown as KeyboardEvent, calls };
  };
  const setup = () => {
    const ran: string[] = [];
    const regions = new Regions();
    const app = { regions } as unknown as AppState;
    regions.register("shortcut", { id: "palette", run: () => void ran.push("palette") });
    regions.register("shortcut", { id: "branch-switcher", run: () => (ran.push("branches"), false) });
    return { app, ran };
  };

  it("runs the entry of the matching id and takes the key", () => {
    const { app, ran } = setup();
    const { e, calls } = key("k", { metaKey: true });
    expect(dispatchShortcut(app, e, true)).toBe(true);
    expect(ran).toEqual(["palette"]);
    expect(calls).toEqual(["prevent", "stop"]);
  });

  it("lets the key through when the entry says there is nothing to do, or nothing matches", () => {
    const { app, ran } = setup();
    expect(dispatchShortcut(app, key("b", { metaKey: true }).e, true)).toBe(false);
    expect(ran).toEqual(["branches"]);
    expect(dispatchShortcut(app, key("x", { metaKey: true }).e, true)).toBe(false);
    expect(dispatchShortcut(app, key("k", { ctrlKey: true }).e, true)).toBe(false);
    expect(dispatchShortcut({ regions: new Regions() } as unknown as AppState, key("k", { metaKey: true }).e, true)).toBe(false);
  });

  it("uses Ctrl on Windows", () => {
    const { app, ran } = setup();
    expect(dispatchShortcut(app, key("k", { ctrlKey: true }).e, false)).toBe(true);
    expect(ran).toEqual(["palette"]);
  });
});

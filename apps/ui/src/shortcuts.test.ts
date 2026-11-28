// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

import { describe, expect, it } from "vitest";

import { SHORTCUTS, matchShortcut, shortcut, shortcutLabel } from "./shortcuts";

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

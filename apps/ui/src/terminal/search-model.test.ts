// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { countLabel, isSearchShortcut, regexProblem, toHex } from "./search-model";

const key = (o: Partial<KeyboardEvent>) => ({ key: "f", metaKey: false, ctrlKey: false, shiftKey: false, altKey: false, ...o });

describe("terminal search model", () => {
  it("opens with ⌘F on macOS and Ctrl+Shift+F elsewhere, never with plain Ctrl+F", () => {
    expect(isSearchShortcut(key({ metaKey: true }), true)).toBe(true);
    expect(isSearchShortcut(key({ ctrlKey: true }), true)).toBe(false);
    expect(isSearchShortcut(key({ ctrlKey: true, shiftKey: true }), false)).toBe(true);
    expect(isSearchShortcut(key({ ctrlKey: true }), false)).toBe(false);
    expect(isSearchShortcut(key({ key: "g", metaKey: true }), true)).toBe(false);
  });
  it("labels the match count", () => {
    expect(countLabel("", 0, 0)).toBe("");
    expect(countLabel("x", 0, 0)).toBe("No results");
    expect(countLabel("x", 2, 12)).toBe("3 of 12");
    expect(countLabel("x", 0, 1000, true)).toBe("1 of 1000+");
  });
  it("reports an invalid regex without throwing", () => {
    expect(regexProblem("a(")).not.toBeNull();
    expect(regexProblem("a+")).toBeNull();
    expect(regexProblem("")).toBeNull();
  });
  it("normalises colours for xterm", () => {
    expect(toHex("#ABC", "#000000")).toBe("#aabbcc");
    expect(toHex("#3E63DD", "#000000")).toBe("#3e63dd");
    expect(toHex("rgb(62, 99, 221)", "#000000")).toBe("#3e63dd");
    expect(toHex("color-mix(in srgb, red, blue)", "#123456")).toBe("#123456");
  });
});

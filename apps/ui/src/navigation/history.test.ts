// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

import { describe, expect, it } from "vitest";

import { MAX_ENTRIES, NavHistory } from "./history";

const h = () => new NavHistory<string>((a, b) => a === b);

describe("NavHistory", () => {
  it("goes back and forward over what was opened", () => {
    const n = h();
    n.record("graph");
    n.record("changes");
    n.record("file");
    expect(n.current).toBe("file");
    expect(n.back()).toBe("changes");
    expect(n.back()).toBe("graph");
    expect(n.back()).toBeUndefined();
    expect(n.canBack).toBe(false);
    expect(n.forward()).toBe("changes");
    expect(n.forward()).toBe("file");
    expect(n.forward()).toBeUndefined();
  });

  it("drops what was forward when something new is opened", () => {
    const n = h();
    for (const v of ["a", "b", "c"]) n.record(v);
    n.back();
    n.back();
    n.record("d");
    expect(n.canForward).toBe(false);
    expect(n.back()).toBe("a");
    expect(n.forward()).toBe("d");
  });

  it("does not repeat the current entry", () => {
    const n = h();
    n.record("a");
    n.record("a");
    expect(n.size).toBe(1);
    expect(n.canBack).toBe(false);
  });

  it("keeps the newest entries", () => {
    const n = h();
    for (let i = 0; i < MAX_ENTRIES + 10; i++) n.record(`v${i}`);
    expect(n.size).toBe(MAX_ENTRIES);
    expect(n.current).toBe(`v${MAX_ENTRIES + 9}`);
  });
});

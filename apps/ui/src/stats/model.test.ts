// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { authorBars, normalizePath, weeklyTrend } from "./model";

describe("statistics model", () => {
  it("buckets days into Monday weeks and keeps the empty weeks between", () => {
    // 2026-11-02 is a Monday.
    const t = weeklyTrend([
      { day: "2026-11-04", commits: 2 },
      { day: "2026-11-08", commits: 1 },
      { day: "2026-11-24", commits: 5 },
    ]);
    expect(t.map((p) => p.value)).toEqual([3, 0, 0, 5]);
    expect(t[1]!.time - t[0]!.time).toBe(7 * 86_400);
    expect(weeklyTrend([])).toEqual([]);
  });

  it("sorts authors by name, never by number", () => {
    const bars = authorBars([
      { name: "Zoe", email: "z@x", commits: 99 },
      { name: "Adam", email: "a@x", commits: 1 },
      { name: "Adam", email: "a2@x", commits: 7 },
    ]);
    expect(bars.map((b) => b.detail)).toEqual(["a2@x", "a@x", "z@x"]);
    expect(bars.map((b) => b.label)).toEqual(["Adam", "Adam", "Zoe"]);
  });

  it("normalises the path filter", () => {
    expect(normalizePath("")).toBeUndefined();
    expect(normalizePath(" / ")).toBeUndefined();
    expect(normalizePath("src/lib/")).toBe("/src/lib");
    expect(normalizePath("/docs")).toBe("/docs");
  });
});

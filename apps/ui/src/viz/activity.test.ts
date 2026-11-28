// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { activityIndex } from "./activity";

const f = (path: string, commits: number, last_change: number) => ({ path, commits, added: 0, removed: 0, last_change });

describe("file activity", () => {
  const idx = activityIndex([f("/src/a.ts", 4, 100), f("/src/b.ts", 1, 300), f("/README.md", 2, 200), f("docs/x.md", 1, 50)]);

  it("adds files up into their folders", () => {
    expect(idx.get("/src")).toMatchObject({ changes: 5, last: 300 });
    expect(idx.get("/docs")).toMatchObject({ changes: 1 });
    expect(idx.get("/docs/x.md")).toMatchObject({ changes: 1 });
  });

  it("measures the share against the busiest entry", () => {
    expect(idx.get("/src")!.share).toBe(1);
    expect(idx.get("/src/a.ts")!.share).toBeCloseTo(0.8);
    expect(idx.get("/README.md")!.share).toBeCloseTo(0.4);
  });

  it("knows nothing about a file that did not change", () => {
    expect(idx.get("/LICENSE")).toBeUndefined();
    expect(activityIndex([]).size).toBe(0);
  });
});

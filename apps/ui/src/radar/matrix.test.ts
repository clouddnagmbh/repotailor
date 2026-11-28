// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import type { ConflictForecast } from "../commands/types";
import { radarMatrix } from "./matrix";

const forecast = (over: Partial<ConflictForecast>): ConflictForecast => ({
  target: { kind: "default-branch" },
  reference: "refs/remotes/origin/main",
  ours: "a",
  theirs: "b",
  up_to_date: false,
  fast_forward: false,
  files: [],
  conflicts: 0,
  ...over,
});

describe("radar matrix", () => {
  const main = forecast({
    files: [
      { path: "/src/login.ts", semantic: false, clean: 1, conflicts: ["lines 12-20", "lines 41-47"] },
      { path: "/package.json", semantic: false, clean: 2, conflicts: [] },
    ],
    conflicts: 1,
    uncommitted: ["README.md"],
  });
  const pr = forecast({
    target: { kind: "pull-request", number: 12, title: "Rework" },
    reference: "refs/pull/12/head",
    files: [{ path: "/src/login.ts", semantic: false, clean: 3, conflicts: [] }],
  });
  const m = radarMatrix([main, pr]);

  it("has a column per forecast and a row per file, sorted by path", () => {
    expect(m.columns.map((c) => [c.kind, c.label])).toEqual([
      ["Default branch", "origin/main"],
      ["Pull request", "pull request #12"],
    ]);
    expect(m.rows.map((r) => r.path)).toEqual(["/README.md", "/package.json", "/src/login.ts"]);
  });

  it("marks collisions, clean merges and local changes in the way, and leaves the rest empty", () => {
    const by = Object.fromEntries(m.rows.map((r) => [r.path, r.cells]));
    expect(by["/src/login.ts"]).toEqual({ "refs/remotes/origin/main": "conflict", "refs/pull/12/head": "clean" });
    expect(by["/package.json"]).toEqual({ "refs/remotes/origin/main": "clean" });
    expect(by["/README.md"]).toEqual({ "refs/remotes/origin/main": "local" });
    expect(m.rows.find((r) => r.path === "/src/login.ts")!.notes).toEqual({ "refs/remotes/origin/main": "lines 12-20, lines 41-47" });
  });

  it("is empty without forecasts", () => {
    expect(radarMatrix([])).toEqual({ columns: [], rows: [] });
  });
});

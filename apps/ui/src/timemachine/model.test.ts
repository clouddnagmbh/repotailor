// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import type { TimelineEntry } from "../commands/types";
import { entryActor, entryDetail, entryTitle, pointOf, shortRef } from "./model";

const snap: TimelineEntry = {
  kind: "snapshot",
  id: "100-1",
  reference: "refs/repotailor/snapshots/main/100-1",
  time: 100,
  reason: "timer",
  worktree: "main",
  commit: "c",
  branch: "main",
  files: ["/a", "/b"],
};
const op: TimelineEntry = {
  kind: "operation",
  id: "101-2",
  action: "commit",
  summary: "Commit 2 files",
  time: 101,
  source: "app",
  worktree: "main",
  refs: [{ name: "refs/heads/main", before: "a", after: "b" }, { name: "HEAD", before: "a", after: "b" }],
  files: ["/a"],
  undoable: true,
  interrupted: true,
};

describe("timeline model", () => {
  it("names points and entries in plain words", () => {
    expect(pointOf(snap)).toEqual({ kind: "snapshot", id: "100-1" });
    expect(pointOf(op, true)).toEqual({ kind: "operation", id: "101-2", before: true });
    expect(entryTitle(snap)).toBe("Snapshot");
    expect(entryTitle(op)).toBe("Commit 2 files");
    expect(entryDetail(snap)).toBe("2 changed files on main");
    expect(entryDetail(op)).toBe("interrupted · 1 ref moved · 1 file");
    expect(shortRef("refs/remotes/origin/main")).toBe("origin/main");
  });
});

describe("entryActor (wave 6)", () => {
  it("names the actor of an operation and nothing else", () => {
    const op: TimelineEntry = { kind: "operation", id: "1-1", action: "commit", summary: "x", time: 1, source: "mcp", worktree: "main", refs: [], undoable: true, interrupted: false };
    expect(entryActor(op)).toBeNull();
    expect(entryActor({ ...op, actor: "agent:claude-code#3" })).toBe("agent:claude-code#3");
  });
});

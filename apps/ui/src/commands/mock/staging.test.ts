// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { toPatch, chosenCount } from "../../staging/model";
import { MockBackend } from "../mock";

describe("mock staging", () => {
  it("discards the chosen lines from the working file and restores them", async () => {
    const { git } = new MockBackend();
    const before = (await git.blob(null, "/README.md")).text;
    const d = await git.indexDiff("/README.md", "unstaged");
    process.stderr.write(JSON.stringify(d.diff) + JSON.stringify(before) + "\n");
    const all = new Set(d.diff.hunks.flatMap((h, hi) => h.lines.flatMap((l, li) => (l.kind === "context" ? [] : [`${hi}:${li}`]))));
    expect(chosenCount(d.diff, all)).toBeGreaterThan(0);
    await git.discardPatch(toPatch(d, all));
    const after = await git.indexDiff("/README.md", "unstaged");
    expect(after.diff.hunks).toEqual([]);
    expect((await git.blob(null, "/README.md")).text).not.toBe(before);
    await git.restoreDiscard("/README.md");
    expect((await git.blob(null, "/README.md")).text).toBe(before);
    expect((await git.indexDiff("/README.md", "unstaged")).diff).toEqual(d.diff);
    await expect(git.restoreDiscard("/README.md")).rejects.toMatchObject({ kind: "not-found" });
  });

  it("refuses a stale choice and an untracked file", async () => {
    const { git } = new MockBackend();
    const d = await git.indexDiff("/README.md", "unstaged");
    const patch = toPatch(d, new Set(["0:1"]));
    await git.stage(["/README.md"]);
    await expect(git.discardPatch({ ...patch, side: "unstaged" })).rejects.toMatchObject({ kind: "git", message: expect.stringContaining("changed since") });
    const fresh = await git.indexDiff("/src/new.txt", "unstaged");
    await expect(git.discardPatch(toPatch(fresh, new Set(["0:0"])))).rejects.toMatchObject({ message: expect.stringContaining("not tracked") });
  });
});

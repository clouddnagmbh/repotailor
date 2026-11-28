// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import type { GitDiff, GitWorkingFile } from "@tailor-kit/git-ui/types";
import { describe, expect, it } from "vitest";

import {
  EMPTY,
  commitLabel,
  commitPaths,
  commitProblem,
  commitSet,
  groups,
  needsIndex,
  order,
  prune,
  split,
  step,
  tickOf,
  toggleFile,
  toggleHunkChoice,
  toggleLineChoice,
} from "./model";

const f = (path: string, state: GitWorkingFile["state"] = "modified", more: Partial<GitWorkingFile> = {}): GitWorkingFile => ({ path, state, unstaged: true, ...more });

const DIFF: GitDiff = {
  path: "/a.txt",
  binary: false,
  hunks: [
    {
      old_start: 1,
      old_lines: 2,
      new_start: 1,
      new_lines: 3,
      lines: [
        { kind: "context", text: "x" },
        { kind: "removed", text: "y" },
        { kind: "added", text: "z" },
        { kind: "added", text: "w" },
      ],
    },
    { old_start: 9, old_lines: 1, new_start: 10, new_lines: 2, lines: [{ kind: "context", text: "q" }, { kind: "added", text: "r" }] },
  ],
};

describe("groups", () => {
  const files = [
    f("/b.txt"),
    f("/a.txt", "modified", { staged: "modified", unstaged: false }),
    f("/c.txt", "conflicted", { unstaged: false }),
    f("/d.txt", "modified", { staged: "modified" }),
  ];

  it("puts conflicts first, then staged, then the rest, each by path", () => {
    expect(groups(files).map((g) => [g.title, g.files.map((x) => x.path)])).toEqual([
      ["Conflicts", ["/c.txt"]],
      ["Staged", ["/a.txt"]],
      ["Changes", ["/b.txt", "/d.txt"]],
    ]);
  });

  it("leaves out empty groups and folds a rename's old path into the new row", () => {
    expect(groups([f("/b.txt")]).map((g) => g.title)).toEqual(["Changes"]);
    const renamed = [f("/old.txt", "deleted"), f("/new.txt", "untracked", { from: "/old.txt" })];
    expect(order(renamed).map((x) => x.path)).toEqual(["/new.txt"]);
  });

  it("walks with up and down and stays at the ends", () => {
    expect(step(files, null, 1)).toBe("/c.txt");
    expect(step(files, null, -1)).toBe("/d.txt");
    expect(step(files, "/c.txt", 1)).toBe("/a.txt");
    expect(step(files, "/d.txt", 1)).toBe("/d.txt");
    expect(step([], null, 1)).toBeNull();
  });

  it("splits a path for a row", () => {
    expect(split("/src/app/main.ts")).toEqual({ dir: "src/app", name: "main.ts" });
    expect(split("/README.md")).toEqual({ dir: "", name: "README.md" });
  });
});

describe("what is ticked", () => {
  const file = f("/a.txt");

  it("everything is ticked at first, unticking a file leaves it out, ticking takes it back whole", () => {
    expect(tickOf(file, EMPTY, DIFF)).toBe("all");
    const off = toggleFile(EMPTY, file, false);
    expect(tickOf(file, off, DIFF)).toBe("none");
    expect(tickOf(file, toggleFile(off, file, true), DIFF)).toBe("all");
  });

  it("unticking one line makes the file partial; unticking all of them leaves it out", () => {
    const one = toggleLineChoice(EMPTY, file, DIFF, 0, 1);
    expect(tickOf(file, one, DIFF)).toBe("some");
    let more = toggleLineChoice(one, file, DIFF, 0, 2);
    more = toggleLineChoice(more, file, DIFF, 0, 3);
    expect(tickOf(file, more, DIFF)).toBe("some");
    const none = toggleLineChoice(more, file, DIFF, 1, 1);
    expect(tickOf(file, none, DIFF)).toBe("none");
    expect(none.excluded.has("/a.txt")).toBe(true);
  });

  it("ticking a line of a left-out file takes only that line", () => {
    const off = toggleFile(EMPTY, file, false);
    const one = toggleLineChoice(off, file, DIFF, 1, 1);
    expect(tickOf(file, one, DIFF)).toBe("some");
    expect(one.excluded.has("/a.txt")).toBe(false);
  });

  it("a hunk box flips all its lines", () => {
    const off = toggleHunkChoice(EMPTY, file, DIFF, 0);
    expect(tickOf(file, off, DIFF)).toBe("some");
    expect(toggleHunkChoice(off, file, DIFF, 0).skipped["/a.txt"]).toBeUndefined();
  });

  it("forgets files that are gone and lines of a diff that changed", () => {
    const choice = toggleLineChoice(toggleFile(EMPTY, f("/gone.txt"), false), file, DIFF, 0, 1);
    const next = prune(choice, [file], () => false);
    expect(next.excluded.size).toBe(0);
    expect(next.skipped).toEqual({});
    expect(prune(choice, [file], () => true).skipped["/a.txt"]).toBeDefined();
  });
});

describe("the commit", () => {
  const a = f("/a.txt");
  const b = f("/b.txt", "modified", { staged: "modified" });
  const c = f("/c.txt", "untracked");
  const files = [a, b, c];

  it("takes all files whole by default and commits without the index", () => {
    const set = commitSet(files, EMPTY, { "/a.txt": DIFF });
    expect(commitPaths(set)).toEqual(["a.txt", "b.txt", "c.txt"]);
    expect(needsIndex(set)).toBe(false);
  });

  it("goes through the index for a partial file or a staged file that is left out", () => {
    const partial = commitSet(files, toggleLineChoice(EMPTY, a, DIFF, 0, 1), { "/a.txt": DIFF });
    expect(partial.partial.map((x) => x.path)).toEqual(["/a.txt"]);
    expect(needsIndex(partial)).toBe(true);
    const out = commitSet(files, toggleFile(EMPTY, b, false), {});
    expect(out.unstage.map((x) => x.path)).toEqual(["/b.txt"]);
    expect(commitPaths(out)).toEqual(["a.txt", "c.txt"]);
    expect(needsIndex(out)).toBe(true);
  });

  it("names a rename's old path too", () => {
    const set = commitSet([f("/new.txt", "untracked", { from: "/old.txt" })], EMPTY, {});
    expect(commitPaths(set)).toEqual(["new.txt", "old.txt"]);
  });

  it("labels the button", () => {
    expect(commitLabel(3, false)).toBe("Commit 3 files");
    expect(commitLabel(1, false)).toBe("Commit 1 file");
    expect(commitLabel(0, false)).toBe("Commit");
    expect(commitLabel(2, true)).toBe("Amend 2 files");
    expect(commitLabel(0, true)).toBe("Amend commit");
  });

  it("says what stops a commit", () => {
    const ok = { message: "m", count: 1, amend: false, conflicted: 0, merging: false };
    expect(commitProblem(ok)).toBeNull();
    expect(commitProblem({ ...ok, conflicted: 2 })).toBe("Resolve the conflicts first.");
    expect(commitProblem({ ...ok, message: "  " })).toBe("Write a message.");
    expect(commitProblem({ ...ok, count: 0 })).toBe("Tick at least one file.");
    expect(commitProblem({ ...ok, count: 0, amend: true })).toBeNull();
    expect(commitProblem({ ...ok, count: 0, merging: true })).toBeNull();
  });
});

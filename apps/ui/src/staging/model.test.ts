// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";
import type { GitDiff, GitIndexDiff } from "@tailor-kit/git-ui/types";

import { chosenCount, choosable, lineKey, moveCursor, stageState, toPatch, toggleHunk, toggleLine } from "./model";

const diff: GitDiff = {
  path: "/a.txt",
  binary: false,
  hunks: [
    {
      old_start: 1, old_lines: 3, new_start: 1, new_lines: 3,
      lines: [
        { kind: "context", text: "one" },
        { kind: "removed", text: "two" },
        { kind: "added", text: "2" },
        { kind: "context", text: "three" },
      ],
    },
    {
      old_start: 10, old_lines: 2, new_start: 10, new_lines: 3,
      lines: [
        { kind: "context", text: "ten" },
        { kind: "added", text: "eleven" },
        { kind: "added", text: "twelve" },
      ],
    },
  ],
};
const d: GitIndexDiff = { side: "unstaged", diff, old: "o", new: "n" };

describe("staging model", () => {
  it("offers only changed lines", () => {
    expect(choosable(diff)).toEqual([{ hunk: 0, line: 1 }, { hunk: 0, line: 2 }, { hunk: 1, line: 1 }, { hunk: 1, line: 2 }]);
  });

  it("names a fully chosen hunk whole and a partly chosen one by lines", () => {
    let chosen = toggleHunk(diff, new Set(), 0);
    chosen = toggleLine(chosen, 1, 2);
    expect(toPatch(d, chosen)).toEqual({ path: "/a.txt", side: "unstaged", old: "o", new: "n", hunks: [{ hunk: 0 }, { hunk: 1, lines: [2] }] });
    expect(chosenCount(diff, chosen)).toBe(3);
  });

  it("toggles a hunk off again and sends nothing for an empty choice", () => {
    const on = toggleHunk(diff, new Set(), 1);
    expect(toggleHunk(diff, on, 1).size).toBe(0);
    expect(toPatch(d, new Set()).hunks).toEqual([]);
    expect(lineKey(1, 2)).toBe("1:2");
  });

  it("moves through the changed lines and stays at the ends", () => {
    expect(moveCursor(diff, null, 1)).toEqual({ hunk: 0, line: 1 });
    expect(moveCursor(diff, null, -1)).toEqual({ hunk: 1, line: 2 });
    expect(moveCursor(diff, { hunk: 0, line: 2 }, 1)).toEqual({ hunk: 1, line: 1 });
    expect(moveCursor(diff, { hunk: 1, line: 2 }, 1)).toEqual({ hunk: 1, line: 2 });
    expect(moveCursor(diff, { hunk: 0, line: 1 }, -1)).toEqual({ hunk: 0, line: 1 });
    expect(moveCursor({ path: "/x", binary: true, hunks: [] }, null, 1)).toBeNull();
  });

  it("tells none, some and all staged from the two sides", () => {
    const empty: GitDiff = { path: "/a.txt", binary: false, hunks: [] };
    expect(stageState(empty, diff)).toBe("none");
    expect(stageState(diff, diff)).toBe("some");
    expect(stageState(diff, empty)).toBe("all");
  });
});

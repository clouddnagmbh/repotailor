// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { LESSONS } from "./lessons";
import { runs } from "./text";

describe("lesson texts", () => {
  it("cuts backticks into code runs", () => {
    expect(runs("Open `menu.txt` now")).toEqual([
      { code: false, text: "Open " },
      { code: true, text: "menu.txt" },
      { code: false, text: " now" },
    ]);
    expect(runs("plain")).toEqual([{ code: false, text: "plain" }]);
  });

  it("has six lessons whose tasks all say how to do it on the command line", () => {
    expect(LESSONS.map((l) => l.id)).toEqual([
      "first-commit",
      "branch-and-merge",
      "merge-conflict",
      "interactive-rebase",
      "undo-anything",
      "rescue-a-secret",
    ]);
    for (const l of LESSONS) {
      expect(l.minutes).toBeLessThanOrEqual(10);
      for (const t of l.tasks) {
        expect(t.command?.length, `${l.id}/${t.id}`).toBeGreaterThan(0);
        // Every backtick in a text is closed.
        expect((t.instructions.match(/`/g) ?? []).length % 2).toBe(0);
        expect(((t.hint ?? "").match(/`/g) ?? []).length % 2).toBe(0);
      }
    }
  });
});

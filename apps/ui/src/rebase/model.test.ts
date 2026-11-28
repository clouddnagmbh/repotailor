// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import type { RebaseTodo, RebaseTodoItem } from "../commands/types";
import {
  arrange,
  autosquash,
  buildRequest,
  changed,
  commitOf,
  fixupTarget,
  fromCommit,
  moveBy,
  moveRow,
  problem,
  publishedCount,
  reorderForDrop,
  rowsFrom,
  setKind,
  setMessage,
  stepOf,
  summary,
} from "./model";

const item = (commit: string, subject: string, extra: Partial<RebaseTodoItem> = {}): RebaseTodoItem => ({
  step: { kind: "pick", commit },
  subject,
  author: "Ada",
  time: 1,
  published: false,
  ...extra,
});

const todo = (...items: RebaseTodoItem[]): RebaseTodo => ({ branch: "main", onto: "o".repeat(40), base: "b".repeat(40), items });
const ids = (rows: { item: RebaseTodoItem }[]) => rows.map((r) => r.item.step.commit);

const T = todo(item("a", "One"), item("b", "Two"), item("c", "Three"), item("d", "Four"));

describe("moving rows", () => {
  it("moves a row to a place, clamped, without touching the input", () => {
    const rows = rowsFrom(T);
    expect(ids(moveRow(rows, 0, 2))).toEqual(["b", "c", "a", "d"]);
    expect(ids(moveRow(rows, 3, 0))).toEqual(["d", "a", "b", "c"]);
    expect(ids(moveRow(rows, 1, 99))).toEqual(["a", "c", "d", "b"]);
    expect(ids(moveRow(rows, 1, -5))).toEqual(["b", "a", "c", "d"]);
    expect(ids(moveRow(rows, 9, 0))).toEqual(["a", "b", "c", "d"]);
    expect(ids(rows)).toEqual(["a", "b", "c", "d"]);
  });

  it("moves one place up or down and stops at the ends", () => {
    const rows = rowsFrom(T);
    expect(ids(moveBy(rows, 2, -1))).toEqual(["a", "c", "b", "d"]);
    expect(ids(moveBy(rows, 1, 1))).toEqual(["a", "c", "b", "d"]);
    expect(ids(moveBy(rows, 0, -1))).toEqual(["a", "b", "c", "d"]);
    expect(ids(moveBy(rows, 3, 1))).toEqual(["a", "b", "c", "d"]);
  });

  it("arranges rows in the order of commit ids", () => {
    const rows = rowsFrom(T);
    expect(ids(arrange(rows, ["c", "a", "d", "b"]))).toEqual(["c", "a", "d", "b"]);
    expect(ids(arrange(rows, ["d"]))).toEqual(["d", "a", "b", "c"]);
  });
});

describe("kinds and messages", () => {
  it("sets the kind of one row; a reword starts from the subject", () => {
    let rows = rowsFrom(T);
    rows = setKind(rows, 1, "reword");
    expect(rows[1]).toMatchObject({ kind: "reword", message: "Two" });
    rows = setMessage(rows, 1, "Second");
    rows = setKind(rows, 1, "squash");
    expect(rows[1]).toMatchObject({ kind: "squash", message: "Second" });
    expect(rows.map((r) => r.kind)).toEqual(["pick", "squash", "pick", "pick"]);
  });

  it("finds the problems that stop a start", () => {
    const rows = rowsFrom(T);
    expect(problem(rows)).toBeNull();
    expect(problem(setKind(rows, 0, "squash"))).toMatch(/first commit cannot be squashed/);
    // Dropped commits do not count: the first one that stays is the first.
    expect(problem(setKind(setKind(rows, 0, "drop"), 1, "fixup"))).toMatch(/first commit cannot be squashed/);
    expect(problem(setKind(setKind(rows, 0, "drop"), 1, "edit"))).toBeNull();
    expect(problem(rows.map((r) => ({ ...r, kind: "drop" as const })))).toMatch(/dropped/);
    expect(problem([])).toMatch(/nothing to rebase/);
  });

  it("knows what changed against the todo", () => {
    const rows = rowsFrom(T);
    expect(changed(T, rows)).toBe(false);
    expect(changed(T, moveBy(rows, 0, 1))).toBe(true);
    expect(changed(T, setKind(rows, 2, "drop"))).toBe(true);
    // A message on a pick does not count: it is not sent.
    expect(changed(T, setMessage(rows, 0, "x"))).toBe(false);
    expect(summary(setKind(setKind(rows, 1, "squash"), 3, "drop"))).toBe("3 commits replayed: 1 squash, 1 drop");
    expect(summary(rows)).toBe("4 commits replayed");
  });
});

describe("the request", () => {
  it("sends the todo as the list shows it", () => {
    let rows = moveBy(rowsFrom(T), 3, -1);
    rows = setKind(rows, 2, "reword");
    rows = setMessage(rows, 2, "Fourth, reworded\n\n");
    rows = setKind(rows, 3, "squash");
    const request = buildRequest({ onto: "origin/main" }, rows, { autosquash: false, allowPublished: false });
    expect(request).toEqual({
      onto: "origin/main",
      autosquash: false,
      steps: [
        { kind: "pick", commit: "a" },
        { kind: "pick", commit: "b" },
        { kind: "reword", commit: "d", message: "Fourth, reworded" },
        { kind: "squash", commit: "c" },
      ],
    });
  });

  it("keeps what the request was opened with and sets the confirmation only when given", () => {
    const rows = rowsFrom(T);
    const base = { branch: "feature", onto: "main", upstream: "x", allow_published: true };
    expect(buildRequest(base, rows, { autosquash: true, allowPublished: false })).not.toHaveProperty("allow_published");
    const sure = buildRequest({ onto: "main" }, rows, { autosquash: true, allowPublished: true });
    expect(sure).toMatchObject({ allow_published: true, autosquash: true });
    expect(buildRequest(base, rows, { autosquash: false, allowPublished: false })).toMatchObject({ branch: "feature", upstream: "x" });
  });

  it("sends a reword without a message as it is: the rebase asks for it when it gets there", () => {
    const rows = setKind(rowsFrom(T), 0, "reword");
    expect(stepOf(setMessage(rows, 0, "  ")[0]!)).toEqual({ kind: "reword", commit: "a" });
    expect(commitOf(rows[0]!)).toBe("a");
  });

  it("counts the commits on a remote", () => {
    const rows = rowsFrom(todo(item("a", "A", { published: true }), item("b", "B"), item("c", "C", { published: true })));
    expect(publishedCount(rows)).toBe(2);
  });

  it("starts from a commit with the commits after its parent", () => {
    expect(fromCommit("abc")).toEqual({ onto: "abc^", upstream: "abc^" });
  });
});

describe("autosquash", () => {
  it("finds what a fixup names", () => {
    expect(fixupTarget("fixup! Add login")).toBe("Add login");
    expect(fixupTarget("squash! fixup! Add login")).toBe("Add login");
    expect(fixupTarget("amend! Add login")).toBe("Add login");
    expect(fixupTarget("Add login")).toBeNull();
  });

  it("moves fixup! and squash! commits behind their target and sets the kind", () => {
    const out = autosquash([
      { commit: "1", subject: "Add login" },
      { commit: "2", subject: "Add logout" },
      { commit: "3", subject: "fixup! Add login" },
      { commit: "4", subject: "Other" },
      { commit: "5", subject: "squash! Add logout" },
      { commit: "6", subject: "fixup! Add login" },
    ]);
    expect(out).toEqual([
      { commit: "1", kind: "pick" },
      { commit: "3", kind: "fixup", into: "1" },
      { commit: "6", kind: "fixup", into: "1" },
      { commit: "2", kind: "pick" },
      { commit: "5", kind: "squash", into: "2" },
      { commit: "4", kind: "pick" },
    ]);
  });

  it("follows a fixup of a fixup to the same commit and leaves one that names nothing", () => {
    const out = autosquash([
      { commit: "1", subject: "Add login" },
      { commit: "2", subject: "fixup! Add login" },
      { commit: "3", subject: "fixup! fixup! Add login" },
      { commit: "4", subject: "fixup! Not there" },
    ]);
    expect(out.map((l) => [l.commit, l.kind])).toEqual([
      ["1", "pick"],
      ["2", "fixup"],
      ["3", "fixup"],
      ["4", "pick"],
    ]);
  });

  it("matches the start of a subject, and only a commit before it", () => {
    const out = autosquash([
      { commit: "0", subject: "fixup! Add" },
      { commit: "1", subject: "Add login" },
      { commit: "2", subject: "fixup! Add" },
    ]);
    expect(out.map((l) => [l.commit, l.kind])).toEqual([
      ["0", "pick"],
      ["1", "pick"],
      ["2", "fixup"],
    ]);
    expect(out[2]?.into).toBe("1");
  });
});

describe("reordering by dropping a commit on another row", () => {
  const order = ["a", "b", "c", "d"];
  it("puts the commit above (newer, later in the todo) or below (older, earlier) the target", () => {
    expect(reorderForDrop(order, "d", "b", "below")).toEqual(["a", "d", "b", "c"]);
    expect(reorderForDrop(order, "a", "c", "above")).toEqual(["b", "c", "a", "d"]);
    expect(reorderForDrop(order, "a", "d", "above")).toEqual(["b", "c", "d", "a"]);
    expect(reorderForDrop(order, "d", "a", "below")).toEqual(["d", "a", "b", "c"]);
  });

  it("says nothing when the order would stay or a commit is unknown", () => {
    expect(reorderForDrop(order, "b", "a", "above")).toBeNull();
    expect(reorderForDrop(order, "a", "b", "below")).toBeNull();
    expect(reorderForDrop(order, "a", "a", "above")).toBeNull();
    expect(reorderForDrop(order, "x", "a", "above")).toBeNull();
  });
});

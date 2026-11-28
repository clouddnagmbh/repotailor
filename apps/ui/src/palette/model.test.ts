// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { dedupe, normalized, parseQuery, rankCommands, remember, MAX_RECENT, type PaletteRow } from "./model";

const row = (id: string, title: string, extra: Partial<PaletteRow> = {}): PaletteRow => ({ id, title, group: "Git", kind: "command", run: () => {}, ...extra });

describe("modes", () => {
  it("reads the first character", () => {
    expect(parseQuery("push")).toEqual({ mode: "commands", rest: "push" });
    expect(parseQuery(">push")).toEqual({ mode: "commands", rest: "push" });
    expect(parseQuery("# fix login")).toEqual({ mode: "commits", rest: "fix login" });
    expect(parseQuery("@feat")).toEqual({ mode: "branches", rest: "feat" });
    expect(parseQuery("/src/a")).toEqual({ mode: "files", rest: "src/a" });
    expect(parseQuery("?")).toEqual({ mode: "help", rest: "" });
    expect(parseQuery("")).toEqual({ mode: "commands", rest: "" });
  });
});

describe("ranking", () => {
  const rows = [
    row("a", "Push…", { group: "Sync" }),
    row("b", "Pull…", { group: "Sync" }),
    row("c", "Time machine", { group: "Safety", keywords: "snapshot restore" }),
    row("d", "Merge…", { group: "Branches" }),
    row("e", "Create pull request…", { group: "Review" }),
  ];

  it("puts what was run last first when nothing is typed, then groups and titles", () => {
    // History first (d, a), then by group in order of appearance (Sync, Safety, Branches, Review).
    expect(rankCommands(rows, "", ["d", "a"]).map((r) => r.id)).toEqual(["d", "a", "b", "c", "e"]);
  });

  it("finds by title, then by keyword and group", () => {
    expect(rankCommands(rows, "pul", []).map((r) => r.id)).toEqual(["b", "e"]);
    expect(rankCommands(rows, "snapshot", []).map((r) => r.id)).toEqual(["c"]);
    expect(rankCommands(rows, "safety", []).map((r) => r.id)).toEqual(["c"]);
    expect(rankCommands(rows, "zzz", [])).toEqual([]);
    expect(rankCommands(rows, "create request", []).map((r) => r.id)).toEqual(["e"]);
  });

  it("lets a command run before win a tie", () => {
    const both = [row("x", "Fetch all"), row("y", "Fetch tags")];
    expect(rankCommands(both, "fetch", []).map((r) => r.id)).toEqual(["x", "y"]);
    expect(rankCommands(both, "fetch", ["y"]).map((r) => r.id)).toEqual(["y", "x"]);
  });
});

describe("history", () => {
  it("keeps each id once, newest first, and a bounded length", () => {
    expect(remember(["a", "b"], "b")).toEqual(["b", "a"]);
    const many = Array.from({ length: MAX_RECENT + 5 }, (_, i) => `id${i}`);
    expect(remember(many, "new")).toHaveLength(MAX_RECENT);
    expect(remember(many, "new")[0]).toBe("new");
  });
});

describe("duplicates", () => {
  it("keeps the first of the commands with the same name", () => {
    expect(normalized("Git: Merge…")).toBe("merge");
    expect(dedupe([row("1", "Merge…"), row("2", "Git: Merge…"), row("3", "Push")]).map((r) => r.id)).toEqual(["1", "3"]);
  });
});

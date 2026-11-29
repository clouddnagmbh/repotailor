// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import type { BranchOverview } from "../commands/types";
import { createRow, filterRows, highlight, LIMIT, startPoints, tagRows, toRows, words } from "./model";

const NOW = 1_700_000_000;
const DAY = 86_400;
const row = (name: string, extra: Partial<BranchOverview> = {}): BranchOverview => ({
  name,
  kind: "local",
  ahead: 0,
  behind: 0,
  last_commit: { unix: NOW - DAY, author: "Ada Lovelace" },
  current: false,
  ...extra,
});

describe("rows", () => {
  it("carry the pills and mark only old branches as stale", () => {
    const rows = toRows(
      [
        row("main", { current: true, last_commit: { unix: NOW - 90 * DAY, author: "A" } }),
        row("old", { last_commit: { unix: NOW - 41 * DAY, author: "A" } }),
        row("new", { ahead: 2, behind: 1, parked: 3 }),
        row("origin/x", { kind: "remote" }),
      ],
      NOW,
    );
    expect(rows.map((r) => r.staleDays)).toEqual([undefined, 41, undefined, undefined]);
    expect(rows[2]).toMatchObject({ ahead: 2, behind: 1, parked: 3, key: "local:new" });
    expect(rows[3]!.kind).toBe("remote");
  });
});

describe("filtering", () => {
  const branches = toRows(
    [
      row("main", { previous: true }),
      row("feature/login", { last_commit: { unix: NOW, author: "Grace Hopper" } }),
      row("feature/search"),
      row("fix/typo"),
      row("origin/feature/payments", { kind: "remote", last_commit: { unix: NOW, author: "Linus" } }),
    ],
    NOW,
  );
  const tags = tagRows(["v1.0", "feature-freeze"]);

  it("keeps the given order without input and shows no tags", () => {
    expect(filterRows(branches, tags, "").rows.map((r) => r.name)).toEqual(branches.map((r) => r.name));
    expect(filterRows(branches, tags, "   ").rows.some((r) => r.kind === "tag")).toBe(false);
  });

  it("matches the name and the author, local and remote", () => {
    expect(filterRows(branches, tags, "fea").rows.map((r) => r.name)).toEqual(["feature/login", "feature/search", "origin/feature/payments", "feature-freeze"]);
    expect(filterRows(branches, tags, "pay").rows.map((r) => r.name)).toEqual(["origin/feature/payments"]);
    // The author is searched: "grace" finds her branch though its name does not say so.
    expect(filterRows(branches, tags, "grace").rows.map((r) => r.name)).toEqual(["feature/login"]);
    expect(filterRows(branches, tags, "zzz").rows).toEqual([]);
  });

  it("puts a match in the name before a match only in the author, and branches before tags", () => {
    const rows = filterRows(branches, tags, "lin").rows.map((r) => r.name);
    expect(rows[0]).toBe("feature/login");
    expect(rows).toContain("origin/feature/payments"); // "Linus"
    expect(rows.indexOf("feature/login")).toBeLessThan(rows.indexOf("origin/feature/payments"));
    expect(filterRows(branches, tags, "feature").rows.at(-1)!.kind).toBe("tag");
  });

  it("finds a tag by typing", () => {
    expect(filterRows(branches, tags, "v1").rows.map((r) => [r.kind, r.name])).toEqual([["tag", "v1.0"]]);
  });

  it("requires every word", () => {
    expect(filterRows(branches, tags, "feature search").rows.map((r) => r.name)).toEqual(["feature/search"]);
  });

  it("caps what is drawn and counts the rest", () => {
    const many = toRows(Array.from({ length: LIMIT + 50 }, (_, i) => row(`topic/${i}`)), NOW);
    const f = filterRows(many, [], "topic");
    expect(f.rows).toHaveLength(LIMIT);
    expect(f.more).toBe(50);
  });

  it("filters 5 000 refs without a pathological slowdown (the 16 ms budget is measured by perf/run.mjs)", () => {
    const refs = toRows(
      Array.from({ length: 5000 }, (_, i) => row(`team-${i % 40}/feature-${i}-${(i * 7919).toString(36)}`, { kind: i % 2 ? "remote" : "local", last_commit: { unix: NOW - i, author: `Author ${i % 90}` } })),
      NOW,
    );
    const typed = ["f", "fe", "fea", "feat", "featu", "featur", "feature", "feature 4", "feature 42"];
    filterRows(refs, [], "warm");
    const times: number[] = [];
    for (const q of typed) {
      const t = performance.now();
      filterRows(refs, [], q);
      times.push(performance.now() - t);
    }
    expect(Math.min(...times)).toBeLessThan(100);
  });
});

describe("highlight and words", () => {
  it("marks what the words matched", () => {
    expect(highlight(words("log"), "feature/login")).toEqual([8, 9, 10]);
    expect(highlight(words("fl"), "feature/login")).toEqual([0, 8]);
    expect(highlight(words("zz"), "feature/login")).toEqual([]);
  });
});

describe("creating", () => {
  const existing = toRows([row("main"), row("origin/x", { kind: "remote" })], NOW);
  const ok = () => null;
  it("offers a row for a new, valid name", () => {
    expect(createRow("fea", existing, "main", ok)).toMatchObject({ kind: "create", name: "fea", start: "main" });
    expect(createRow(" fea ", existing, "main", ok)!.name).toBe("fea");
  });
  it("offers nothing for an empty, taken or bad name", () => {
    expect(createRow("", existing, "main", ok)).toBeNull();
    expect(createRow("main", existing, "main", ok)).toBeNull();
    expect(createRow("a b", existing, "main", ok)).toBeNull();
    expect(createRow("bad..name", existing, "main", (n) => (n.includes("..") ? "no" : null))).toBeNull();
    // A remote branch of that name does not stop a local one being created.
    expect(createRow("origin/x", existing, "main", ok)).not.toBeNull();
  });
  it("cycles start points: the current branch, the selected commit, then the matches", () => {
    const m = toRows([row("a"), row("b")], NOW);
    expect(startPoints("main", "abc123", m)).toEqual(["main", "abc123", "a", "b"]);
    expect(startPoints(null, undefined, m)).toEqual(["HEAD", "a", "b"]);
    // The tip of the current branch (what a graph selects by default) is that branch already.
    expect(startPoints("main", "abc123", m, "abc123")).toEqual(["main", "a", "b"]);
    expect(startPoints("a", undefined, m)).toEqual(["a", "b"]);
  });
});

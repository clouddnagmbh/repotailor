// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The mock keeps the rules of rpt_app::groups: these are the cases of crates/rpt-app/src/groups.rs
// (and tests/groups.rs), plus the mock's open and close of a group.

import { describe, expect, it } from "vitest";

import { MOCK_REPOSITORIES, MockBackend } from "../commands/mock";
import type { RepoSet } from "../commands/types";
import { barItems, parseGroupQuery, scopeEntries, visibleTabs } from "./model";
import { assignRepo, collapseGroup, createGroup, members, MAX_NAME, removeGroup, renameGroup } from "./rules";

const [A, B, C] = MOCK_REPOSITORIES.map((r) => r.id) as [string, string, string];
const tab = (id: string) => MOCK_REPOSITORIES.find((r) => r.id === id)!;
const set = (): RepoSet => ({ tabs: [tab(A), tab(B)], active: B });

describe("group rules follow rpt_app::groups", () => {
  it("a repository is in at most one group", () => {
    const s = set();
    const one = createGroup(s, "One", [A, "/r/x"]);
    const two = createGroup(s, "Two", [A, A]);
    expect(members(s, one)).toEqual(["/r/x"]);
    expect(members(s, two)).toEqual([A]);
    assignRepo(s, "/r/x", two, 0);
    expect(members(s, two)).toEqual(["/r/x", A]);
    expect(members(s, one)).toEqual([]);
    assignRepo(s, A);
    expect(members(s, two)).toEqual(["/r/x"]);
  });

  it("names are trimmed, checked and unique without regard to case", () => {
    const s = set();
    const id = createGroup(s, "  Work ", []);
    expect(s.groups![0]!.name).toBe("Work");
    expect(() => createGroup(s, "work", [])).toThrow(/exists/);
    expect(() => createGroup(s, "  ", [])).toThrow(/needs a name/);
    expect(() => createGroup(s, "x".repeat(MAX_NAME + 1), [])).toThrow(/at most/);
    renameGroup(s, id, "WORK");
    const other = createGroup(s, "Other", []);
    expect(() => renameGroup(s, other, "work")).toThrow(/exists/);
    expect(() => renameGroup(s, "g-none", "Z")).toThrowError(expect.objectContaining({ kind: "not-found" }));
  });

  it("ids are unique within one millisecond", () => {
    const s = set();
    const ids = Array.from({ length: 20 }, (_, i) => createGroup(s, `G${i}`, []));
    expect(new Set(ids).size).toBe(20);
  });

  it("collapse and remove; removing keeps the repositories and the JSON key goes away", () => {
    const s = set();
    const id = createGroup(s, "G", [A]);
    collapseGroup(s, id, true);
    expect(s.groups![0]!.collapsed).toBe(true);
    removeGroup(s, id);
    expect(s.groups).toBeUndefined();
    expect(s.tabs).toHaveLength(2);
  });
});

describe("MockGroups follows the desktop commands", () => {
  it("opens closed members, closes open ones, keeps the membership and refuses without change", async () => {
    const mock = new MockBackend();
    await mock.tabs.open(A);
    let s = await mock.groups.create("Work", [A, B]);
    const gid = s.groups![0]!.id;
    expect(s.tabs.map((t) => t.id)).toEqual([A]);
    s = await mock.groups.open(gid);
    expect(s.tabs.map((t) => t.id)).toEqual([A, B]);
    s = await mock.groups.close(gid);
    expect(s.tabs).toEqual([]);
    expect(s.groups![0]!.repos).toEqual([A, B]);
    await expect(mock.groups.rename("g-none", "X")).rejects.toMatchObject({ kind: "not-found" });
    await expect(mock.groups.open("g-none")).rejects.toMatchObject({ kind: "not-found" });
    expect(await mock.groups.list()).toEqual(s);
  });

  it("skips a member that is gone and fails only when none opens", async () => {
    const mock = new MockBackend();
    let s = await mock.groups.create("G", ["/nope", A]);
    s = await mock.groups.open(s.groups![0]!.id);
    expect(s.tabs.map((t) => t.id)).toEqual([A]);
    expect(s.groups![0]!.repos).toHaveLength(2);
    s = await mock.groups.create("H", ["/nope"]);
    await expect(mock.groups.open(s.groups![1]!.id)).rejects.toMatchObject({ kind: "not-found" });
  });
});

describe("tab bar layout and switcher scope", () => {
  const s = (): RepoSet => {
    const x: RepoSet = { tabs: [tab(A), tab(B), tab(C)], active: B };
    createGroup(x, "Work", [B, "/closed/repo"]);
    createGroup(x, "My Stuff", [C]);
    return x;
  };

  it("shows ungrouped tabs first, then each group with its open members", () => {
    const items = barItems(s());
    expect(items.map((i) => (i.kind === "group" ? `[${i.group.name} ${i.open}/${i.total}]` : i.tab.name))).toEqual([
      "repotailor",
      "[Work 1/2]",
      "requesttailor",
      "[My Stuff 1/1]",
      "requesttailor-review",
    ]);
    expect(items.find((i) => i.kind === "group")).toMatchObject({ hasActive: true });
    const folded = s();
    collapseGroup(folded, folded.groups![0]!.id, true);
    expect(barItems(folded).map((i) => i.kind)).toEqual(["tab", "group", "group", "tab"]);
  });

  it("visibleTabs is the on-screen order: ungrouped first, then groups, collapsed ones skipped", () => {
    const x: RepoSet = { tabs: [tab(A), tab(B), tab(C)], active: A };
    expect(visibleTabs(x).map((t) => t.id)).toEqual([A, B, C]);
    const g = createGroup(x, "Work", [A, B]);
    expect(visibleTabs(x).map((t) => t.id)).toEqual([C, A, B]);
    collapseGroup(x, g, true);
    expect(visibleTabs(x).map((t) => t.id)).toEqual([C]);
  });

  it("group: filters the entries by group, with the rest left for the fuzzy filter", () => {
    const x = s();
    const entries = [
      { id: `open:${A}` },
      { id: `open:${B}` },
      { id: "recent:/closed/repo" },
      { id: `open:${C}` },
      { id: "cmd:clone" },
    ];
    const groups = x.groups!;
    expect(scopeEntries(entries, "group:work", groups).entries.map((e) => e.id)).toEqual([`open:${B}`, "recent:/closed/repo"]);
    expect(scopeEntries(entries, "GROUP:Work req", groups).rest).toBe("req");
    expect(scopeEntries(entries, "group:my stuff", groups).entries.map((e) => e.id)).toEqual([`open:${C}`]);
    expect(scopeEntries(entries, "group:my review", groups).rest).toBe("review");
    expect(scopeEntries(entries, "group:nothing", groups).entries).toEqual([]);
    expect(scopeEntries(entries, "gt", groups).entries).toBe(entries);
    expect(parseGroupQuery("group:wo", groups).group?.name).toBe("Work");
  });
});

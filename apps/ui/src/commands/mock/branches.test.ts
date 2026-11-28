// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { MockBackend } from "../mock";
import type { BranchOverview } from "../types";
import { MockBranches, order } from "./branches";

const row = (name: string, extra: Partial<BranchOverview> = {}): BranchOverview => ({
  name,
  kind: "local",
  ahead: 0,
  behind: 0,
  last_commit: { unix: 100, author: "A" },
  current: false,
  ...extra,
});

/** The showcase has uncommitted changes, which block a switch in the kit's mock (it knows nothing of parking). */
async function clean(backend: MockBackend): Promise<MockBackend> {
  await backend.git.setIdentity({ name: "Ada Lovelace", email: "ada@example.org" });
  const status = await backend.git.status();
  await backend.git.commit("Save work", status.files.map((f) => f.path));
  return backend;
}

describe("the mock's branch rows", () => {
  it("come from the mock Git: local branches with their counts, no remote twin of a local branch", async () => {
    const rows = await new MockBackend().branches.list();
    expect(rows.map((r) => r.name).sort()).toEqual(["feature/auth", "main"]);
    const main = rows.find((r) => r.name === "main")!;
    expect(main).toMatchObject({ kind: "local", current: true, upstream: "origin/main" });
    expect(main.last_commit.author).not.toBe("");
    expect(main.last_commit.unix).toBeGreaterThan(1_000_000_000);
  });

  it("show a remote branch that has no local one, and make it a local one when switched to", async () => {
    const backend = await clean(new MockBackend());
    backend.git.remoteCommit({ "search.md": "x\n" }, "Search", "feature/search");
    await backend.git.apply({ action: "fetch" });
    const rows = await backend.branches.list();
    expect(rows.find((r) => r.name === "origin/feature/search")).toMatchObject({ kind: "remote", ahead: 0, behind: 0 });
    await backend.git.apply({ action: "switch", target: "origin/feature/search" });
    const after = await backend.branches.list();
    expect(after.find((r) => r.name === "feature/search")?.current).toBe(true);
    expect(after.some((r) => r.name === "origin/feature/search")).toBe(false);
  });

  it("know the previous branch after a switch, and list it first", async () => {
    const backend = await clean(new MockBackend());
    expect((await backend.branches.list()).some((r) => r.previous)).toBe(false);
    await backend.git.apply({ action: "switch", target: "feature/auth" });
    const rows = await backend.branches.list();
    expect(rows[0]).toMatchObject({ name: "main", previous: true });
    expect(rows.find((r) => r.name === "feature/auth")).toMatchObject({ current: true });
    await backend.git.apply({ action: "switch", target: "main" });
    expect((await backend.branches.list())[0]).toMatchObject({ name: "feature/auth", previous: true });
  });

  it("count parked files", async () => {
    const backend = new MockBackend();
    backend.parking.seed([{ branch: "feature/auth", worktree: "main", reference: "r", commit: "c", base: "b", time: 1, files: ["/a", "/b"], orphaned: false }]);
    const rows = await backend.branches.list();
    expect(rows.find((r) => r.name === "feature/auth")!.parked).toBe(2);
    expect(rows.find((r) => r.name === "main")!.parked).toBeUndefined();
  });

  it("can carry made-up branches for a demo or a measurement", async () => {
    const backend = new MockBackend();
    backend.branches.seed(MockBranches.synthetic(5000, 1_700_000_000));
    const rows = await backend.branches.list();
    expect(rows).toHaveLength(5002);
    expect(rows.filter((r) => r.kind === "remote").length).toBe(2500);
  });
});

describe("the order", () => {
  it("is previous, the ten most recently used, then local and remote by last commit", () => {
    const rows = [
      row("old", { last_commit: { unix: 1, author: "A" } }),
      row("origin/z", { kind: "remote", last_commit: { unix: 900, author: "A" } }),
      row("new", { last_commit: { unix: 500, author: "A" } }),
      row("used1", { last_used: 50 }),
      row("used2", { last_used: 60 }),
      row("prev", { previous: true, last_used: 10 }),
    ];
    expect(order(rows).map((r) => r.name)).toEqual(["prev", "used2", "used1", "new", "old", "origin/z"]);
  });

  it("pushes recent branches beyond the tenth down to the commit order", () => {
    const rows = Array.from({ length: 12 }, (_, i) => row(`b${i}`, { last_used: 1000 + i, last_commit: { unix: i, author: "A" } }));
    const names = order(rows).map((r) => r.name);
    expect(names.slice(0, 10)).toEqual(["b11", "b10", "b9", "b8", "b7", "b6", "b5", "b4", "b3", "b2"]);
    expect(names.slice(10)).toEqual(["b1", "b0"]);
  });
});

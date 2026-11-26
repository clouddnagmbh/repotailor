// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// The mock keeps the rules of gt_app::RepoSet: these are the cases of crates/gt-app/src/repos.rs.

import { describe, expect, it } from "vitest";

import { BackendError } from "./backend";
import { MOCK_REPOSITORIES, MockBackend, MockTabs } from "./mock";
import type { RepoSet } from "./types";

const [A, B, C] = MOCK_REPOSITORIES.map((r) => r.id) as [string, string, string];
const names = (s: RepoSet) => s.tabs.map((t) => t.name);
const active = (s: RepoSet) => s.tabs.find((t) => t.id === s.active)?.name ?? null;

async function abc(): Promise<MockTabs> {
  const tabs = new MockTabs();
  for (const id of [A, B, C]) await tabs.open(id);
  return tabs;
}

describe("MockTabs follows gt_app::RepoSet", () => {
  it("opens in order and activates", async () => {
    const s = await (await abc()).list();
    expect(names(s)).toEqual(["gittailor", "requesttailor", "requesttailor-review"]);
    expect(active(s)).toBe("requesttailor-review");
  });

  it("opening an open repository, also from a subfolder, activates it without a second tab", async () => {
    const tabs = await abc();
    const s = await tabs.open(`${A}/crates/gt-app`);
    expect(s.tabs).toHaveLength(3);
    expect(active(s)).toBe("gittailor");
  });

  it("refuses a folder outside every working tree", async () => {
    await expect(new MockTabs().open("/tmp/plain")).rejects.toMatchObject({ kind: "not-found" });
  });

  it("activate needs an open tab", async () => {
    const tabs = await abc();
    expect(active(await tabs.activate(B))).toBe("requesttailor");
    await expect(tabs.activate("/x")).rejects.toBeInstanceOf(BackendError);
    expect(active(await tabs.list())).toBe("requesttailor");
  });

  it("closing the active tab activates the right, then the left neighbour", async () => {
    const tabs = await abc();
    await tabs.activate(B);
    expect(active(await tabs.close(B))).toBe("requesttailor-review");
    expect(active(await tabs.close(C))).toBe("gittailor");
    expect(await tabs.close(A)).toEqual({ tabs: [], active: null });
  });

  it("closing another tab keeps the active one", async () => {
    const tabs = await abc();
    const s = await tabs.close(A);
    expect(names(s)).toEqual(["requesttailor", "requesttailor-review"]);
    expect(active(s)).toBe("requesttailor-review");
    await expect(tabs.close(A)).rejects.toMatchObject({ kind: "not-found" });
  });

  it("reorder moves and clamps", async () => {
    const tabs = await abc();
    expect(names(await tabs.reorder(C, 0))).toEqual(["requesttailor-review", "gittailor", "requesttailor"]);
    const s = await tabs.reorder(C, 99);
    expect(names(s)).toEqual(["gittailor", "requesttailor", "requesttailor-review"]);
    expect(active(s)).toBe("requesttailor-review");
  });

  it("the picker opens the next repository; a cancelled picker changes nothing", async () => {
    const tabs = new MockTabs({ picks: [B, null] });
    expect(active(await tabs.pick())).toBe("requesttailor");
    expect(names(await tabs.pick())).toEqual(["requesttailor"]);
    const auto = new MockTabs();
    await auto.pick();
    expect(names(await auto.pick())).toEqual(["gittailor", "requesttailor"]);
  });

  it("returns copies: changing an answer does not change the set", async () => {
    const tabs = await abc();
    const s = await tabs.list();
    s.tabs.pop();
    expect((await tabs.list()).tabs).toHaveLength(3);
  });
});

describe("BackendError.from", () => {
  it("keeps the command layer's kind and turns anything else into shell", () => {
    expect(BackendError.from({ kind: "io", message: "denied" })).toMatchObject({ kind: "io", message: "denied" });
    expect(BackendError.from("command tabs_x not found")).toMatchObject({ kind: "shell" });
    expect(BackendError.from({ kind: "weird", message: "x" })).toMatchObject({ kind: "shell" });
  });
});

describe("MockBackend Git part", () => {
  it("serves the kit's demo repository in the showcase scenario", async () => {
    const backend = new MockBackend();
    expect(backend.kind).toBe("mock");
    const status = await backend.git.status();
    expect(status.files.map((f) => f.path).sort()).toEqual(["README.md", "docs/blocked.txt", "src/new.txt"]);
    expect((await backend.git.log(50)).map((c) => c.summary)).toContain("Initial commit");
    expect((await backend.git.blame("HEAD", "/src/app.txt")).lines).toBeGreaterThan(0);
  });

  it("takes another scenario", async () => {
    expect((await new MockBackend({ scenario: "clean" }).git.status()).files).toEqual([]);
  });
});

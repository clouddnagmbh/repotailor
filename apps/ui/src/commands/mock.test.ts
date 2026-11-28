// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The mock keeps the rules of rpt_app::RepoSet: these are the cases of crates/rpt-app/src/repos.rs.

import { describe, expect, it } from "vitest";

import { BackendError } from "./backend";
import { MOCK_REPOSITORIES, MockBackend, MockTabs } from "./mock";
import type { Profile, RepoSet } from "./types";

const [A, B, C] = MOCK_REPOSITORIES.map((r) => r.id) as [string, string, string];
const names = (s: RepoSet) => s.tabs.map((t) => t.name);
const active = (s: RepoSet) => s.tabs.find((t) => t.id === s.active)?.name ?? null;

async function abc(): Promise<MockTabs> {
  const tabs = new MockTabs();
  for (const id of [A, B, C]) await tabs.open(id);
  return tabs;
}

describe("MockTabs follows rpt_app::RepoSet", () => {
  it("opens in order and activates", async () => {
    const s = await (await abc()).list();
    expect(names(s)).toEqual(["repotailor", "requesttailor", "requesttailor-review"]);
    expect(active(s)).toBe("requesttailor-review");
  });

  it("opening an open repository, also from a subfolder, activates it without a second tab", async () => {
    const tabs = await abc();
    const s = await tabs.open(`${A}/crates/rpt-app`);
    expect(s.tabs).toHaveLength(3);
    expect(active(s)).toBe("repotailor");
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
    expect(active(await tabs.close(C))).toBe("repotailor");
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
    expect(names(await tabs.reorder(C, 0))).toEqual(["requesttailor-review", "repotailor", "requesttailor"]);
    const s = await tabs.reorder(C, 99);
    expect(names(s)).toEqual(["repotailor", "requesttailor", "requesttailor-review"]);
    expect(active(s)).toBe("requesttailor-review");
  });

  it("the picker opens the next repository; a cancelled picker changes nothing", async () => {
    const tabs = new MockTabs({ picks: [B, null] });
    expect(active(await tabs.pick())).toBe("requesttailor");
    expect(names(await tabs.pick())).toEqual(["requesttailor"]);
    const auto = new MockTabs();
    await auto.pick();
    expect(names(await auto.pick())).toEqual(["repotailor", "requesttailor"]);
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

describe("MockProfiles follows rpt_app::profiles", () => {
  const profile = (id: string, rules: Profile["rules"] = []): Profile => ({
    id,
    name: id,
    identity: { name: `${id} name`, email: `${id}@example.com` },
    rules,
  });

  it("resolves chosen, remote (owner before host), folder, default, none", async () => {
    const backend = new MockBackend({ initial: { tabs: [MOCK_REPOSITORIES[0]!], active: A } });
    const p = backend.profiles;
    expect((await p.resolve()).reason).toBe("none");
    await p.save(profile("def"));
    await p.setDefault("def");
    expect((await p.resolve()).reason).toBe("default");
    await p.save(profile("dir", [{ kind: "folder", path: "/Users/dev/src" }]));
    expect(await p.resolve()).toMatchObject({ reason: "folder", profile: { id: "dir" } });
    await p.save(profile("host", [{ kind: "remote", host: "git.example.com" }]));
    expect(await p.resolve()).toMatchObject({ reason: "remote", profile: { id: "host" } });
    await p.save(profile("owner", [{ kind: "remote", host: "GIT.example.com", owner: "Acme" }]));
    expect(await p.resolve()).toMatchObject({ reason: "remote", profile: { id: "owner" } });
    await p.assign("def");
    expect(await p.resolve()).toMatchObject({ reason: "chosen", profile: { id: "def" } });
    await p.assign("dir", true);
    expect(await p.resolve()).toMatchObject({ reason: "chosen", profile: { id: "dir" } });
  });

  it("the longer folder wins and a deleted default is cleared", async () => {
    const backend = new MockBackend({ initial: { tabs: [MOCK_REPOSITORIES[0]!], active: A } });
    const p = backend.profiles;
    await p.save(profile("short", [{ kind: "folder", path: "/Users/dev" }]));
    await p.save(profile("long", [{ kind: "folder", path: "~/src/repotailor" }]));
    expect(await p.resolve()).toMatchObject({ profile: { id: "long" } });
    await p.setDefault("short");
    expect((await p.delete("short")).default_id).toBeUndefined();
  });

  it("refuses bad input and takes the identity from the profile, not the configuration", async () => {
    const backend = new MockBackend({ initial: { tabs: [MOCK_REPOSITORIES[0]!], active: A } });
    await expect(backend.profiles.save({ ...profile("x"), identity: { name: "A", email: "a<b" } })).rejects.toBeInstanceOf(BackendError);
    expect(await backend.git.identity()).toBeNull();
    await backend.profiles.save(profile("w", [{ kind: "folder", path: "/Users/dev/src" }]));
    expect(await backend.git.identity()).toEqual({ name: "w name", email: "w@example.com" });
  });
});

describe("MockBackend workspace part (wave 1, strand C)", () => {
  it("clone opens the new repository as the active tab, named after the address or the request", async () => {
    const backend = new MockBackend();
    const set = await backend.workspace.clone({ url: "https://github.com/acme/orders.git" });
    expect(set.tabs.map((t) => t.name)).toEqual(["orders"]);
    expect(set.active).toBe(set.tabs[0]!.id);
    const named = await backend.workspace.clone({ url: "git@github.com:acme/orders.git", parent: "/Users/dev/work", name: "api" });
    expect(named.tabs.at(-1)).toMatchObject({ id: "/Users/dev/work/api", name: "api", location: "~/work/api" });
  });

  it("clone refuses an empty address, a name with slashes and an unreachable host", async () => {
    const backend = new MockBackend();
    await expect(backend.workspace.clone({ url: "  " })).rejects.toMatchObject({ kind: "invalid" });
    await expect(backend.workspace.clone({ url: "https://a/b.git", name: "x/y" })).rejects.toMatchObject({ kind: "invalid" });
    await expect(backend.workspace.clone({ url: "https://nowhere.invalid/x.git" })).rejects.toMatchObject({ kind: "git" });
    expect((await backend.tabs.list()).tabs).toEqual([]);
  });

  it("init creates numbered repositories", async () => {
    const backend = new MockBackend();
    await backend.workspace.init();
    const set = await backend.workspace.init();
    expect(set.tabs.map((t) => t.name)).toEqual(["new-repository", "new-repository-2"]);
  });

  it("recent lists what was opened, newest first, then the other known repositories", async () => {
    const backend = new MockBackend();
    await backend.tabs.open(MOCK_REPOSITORIES[1]!.id);
    await backend.tabs.open(MOCK_REPOSITORIES[0]!.id);
    expect((await backend.workspace.recent()).map((t) => t.name)).toEqual(["repotailor", "requesttailor", "requesttailor-review"]);
  });

  it("summaries come from the mock Git unless the scenario overrides them; sync settings keep a minimum", async () => {
    const [a, b] = MOCK_REPOSITORIES;
    const backend = new MockBackend({ summaries: { [b!.id]: { behind: 4 } }, fetchIssues: [a!.id] });
    expect(await backend.workspace.summary(a!.id)).toMatchObject({ id: a!.id, branch: "main", ahead: 2, behind: 0, changes: 3 });
    expect((await backend.workspace.summary(b!.id)).behind).toBe(4);
    expect((await backend.workspace.fetchIssues()).map((i) => i.id)).toEqual([a!.id]);
    expect(await backend.workspace.setSyncSettings({ background_fetch: false, interval_secs: 5 })).toEqual({ background_fetch: false, interval_secs: 60 });
  });
});

describe("MockProfiles keeps the data of add-ons (wave 6)", () => {
  it("hands extensions back unchanged and refuses odd keys", async () => {
    const backend = new MockBackend({ initial: { tabs: [MOCK_REPOSITORIES[0]!], active: A } });
    const extensions = { assistant: { limits: [1, 2.5], name: "Zoë" }, "x-1": null };
    const p: Profile = { id: "a", name: "a", identity: { name: "A", email: "a@example.com" }, rules: [], extensions };
    await backend.profiles.save(p);
    const listed = await backend.profiles.list();
    expect(listed.profiles[0]!.extensions).toEqual(extensions);
    await backend.profiles.save({ ...listed.profiles[0]!, name: "Renamed" });
    expect((await backend.profiles.list()).profiles[0]).toMatchObject({ name: "Renamed", extensions });
    await expect(backend.profiles.save({ ...p, extensions: { "Bad Key": 1 } })).rejects.toBeInstanceOf(BackendError);
  });
});

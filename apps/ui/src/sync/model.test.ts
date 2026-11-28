// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import type { SyncOverview } from "../commands/types";
import { actionOf, ago, explain, primary, pullTitle, type SyncContext, stateOf } from "./model";

const NOW = 1_700_000_000;
const ctx: SyncContext = { now: NOW, remote: "origin", collisions: [], problem: null };
const o = (extra: Partial<SyncOverview> = {}): SyncOverview => ({
  branch: "main",
  upstream: "origin/main",
  ahead: 0,
  behind: 0,
  incoming: [],
  outgoing: [],
  touched_both: [],
  fetched_at: NOW - 12,
  ...extra,
});

describe("the six states of the sync cluster", () => {
  it("nothing to do: Fetch, grey, with the age of the last fetch", () => {
    const p = primary(o(), ctx);
    expect([p.kind, p.state, p.label, p.emphasis]).toEqual(["fetch", "idle", "Fetch", false]);
    expect(p.plan).toBe("Fetched 12 s ago.");
  });
  it("only behind: Pull with the number and a fast-forward plan", () => {
    const p = primary(o({ behind: 3 }), ctx);
    expect([p.kind, p.label, p.emphasis]).toEqual(["pull", "Pull ↓3", true]);
    expect(p.plan).toBe("3 commits from origin/main, fast-forward.");
  });
  it("only ahead: Push with the number", () => {
    const p = primary(o({ ahead: 1 }), ctx);
    expect([p.kind, p.label]).toEqual(["push", "Push ↑1"]);
    expect(p.plan).toBe("1 commit to origin/main.");
  });
  it("both: Resolve, which opens the picture and runs nothing", () => {
    const x = o({ ahead: 2, behind: 3 });
    const p = primary(x, ctx);
    expect([p.kind, p.label]).toEqual(["resolve", "Resolve ↓3 ↑2…"]);
    expect(actionOf(p.kind, x, "origin")).toBeNull();
  });
  it("no upstream: Publish branch, and only when there is a remote", () => {
    const x = o({ upstream: undefined });
    expect(primary(x, ctx).kind).toBe("publish");
    expect(actionOf("publish", x, "origin")).toEqual({ action: "publish", branch: "main", remote: "origin" });
    expect(stateOf(x, { remote: null })).toBe("idle");
  });
  it("detached HEAD: only Fetch", () => {
    expect(primary(o({ branch: "" }), ctx).state).toBe("detached");
  });
  it("a collision from the radar and a fetch problem are warnings, never a different button", () => {
    const c = primary(o({ behind: 2 }), { ...ctx, collisions: ["/a", "/b"] });
    expect(c.kind).toBe("pull");
    expect(c.warning).toBe("2 files would collide with origin/main.");
    const f = primary(o(), { ...ctx, problem: "Network is unreachable" });
    expect(f.kind).toBe("fetch");
    expect(f.warning).toBe("Could not reach the server: Network is unreachable");
  });
});

describe("words", () => {
  it("ages", () => {
    expect(ago(100, 40)).toBe("1 min ago");
    expect(ago(NOW, NOW - 7_300)).toBe("2 h ago");
    expect(ago(NOW, NOW - 3 * 86_400)).toBe("3 days ago");
  });
  it("the sentence under the diverged picture", () => {
    expect(explain(o({ base: "4f4a40b".padEnd(40, "0"), ahead: 1, behind: 1 }))).toBe("You and origin/main both added commits since 4f4a40b.");
  });
  it("a pull request title: the one commit, else the branch's name", () => {
    expect(pullTitle(o({ outgoing: [{ id: "a", summary: "Add login", author: "A", unix: 1 }] }), "feature/add-login")).toBe("Add login");
    expect(pullTitle(o({ ahead: 2 }), "feature/add-login")).toBe("Add login");
  });
});

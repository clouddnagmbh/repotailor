// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { MemoryNavHistory } from "./memory";
import { NAV_MAX_ENTRIES, type NavEntry } from "./types";

const e = (view: NavEntry["view"], selection: NavEntry["selection"] = {}, tab = "t1"): NavEntry => ({ tab, view, selection });

describe("MemoryNavHistory", () => {
  it("goes back and forward over what was opened and drops the forward stops on a new one", () => {
    let t = 0;
    const h = new MemoryNavHistory(() => (t += 5000));
    h.record(e({ kind: "graph" }));
    h.record(e({ kind: "changes" }));
    h.record(e({ kind: "file", path: "/a" }));
    expect(h.back()?.view).toEqual({ kind: "changes" });
    expect(h.canForward).toBe(true);
    h.record(e({ kind: "blame", path: "/a" }));
    expect(h.canForward).toBe(false);
    expect(h.back()?.view).toEqual({ kind: "changes" });
    expect(h.forward()?.view).toEqual({ kind: "blame", path: "/a" });
  });

  it("records the same stop once and replaces quick selections in the same view", () => {
    let t = 10_000;
    const h = new MemoryNavHistory(() => t);
    h.record(e({ kind: "graph" }, { commit: "a" }));
    h.record(e({ kind: "graph" }, { commit: "a" }));
    expect(h.size).toBe(1);
    t += 200;
    h.record(e({ kind: "graph" }, { commit: "b" }));
    t += 200;
    h.record(e({ kind: "graph" }, { commit: "c" }));
    expect(h.size).toBe(1);
    expect(h.current?.selection).toEqual({ commit: "c" });
    t += 2000;
    h.record(e({ kind: "graph" }, { commit: "d" }));
    expect(h.size).toBe(2);
  });

  it("keeps at most NAV_MAX_ENTRIES, forgets a closed tab and tells its listeners", () => {
    let t = 0;
    const h = new MemoryNavHistory(() => (t += 5000));
    let calls = 0;
    const stop = h.subscribe(() => calls++);
    for (let i = 0; i < NAV_MAX_ENTRIES + 5; i++) h.record(e({ kind: "file", path: `/f${i}` }));
    expect(h.size).toBe(NAV_MAX_ENTRIES);
    h.record(e({ kind: "graph" }, {}, "t2"));
    h.forget("t2");
    expect(h.current?.tab).toBe("t1");
    expect(calls).toBeGreaterThan(NAV_MAX_ENTRIES);
    stop();
    const before = calls;
    h.back();
    expect(calls).toBe(before);
  });
});

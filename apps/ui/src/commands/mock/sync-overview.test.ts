// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The mock's overview follows the rules of `rpt_app::sync_overview` (crates/rpt-app/tests/
// sync_overview.rs): set differences of the two tips, the newest common commit as the base, the
// files both sides changed, no upstream means no numbers, `against` compares any two refs.

import type { MockGitScenario } from "@tailor-kit/git-ui/mock";
import { describe, expect, it } from "vitest";

import { MockBackend } from "../mock";

async function on(scenario: MockGitScenario) {
  const b = new MockBackend({ scenario });
  await b.git.status();
  return b;
}

describe("mock sync overview", () => {
  it("clean: nothing to do, fetched a moment ago", async () => {
    const o = await (await on("clean")).syncOverview.get();
    expect([o.branch, o.upstream, o.ahead, o.behind]).toEqual(["main", "origin/main", 0, 0]);
    expect(o.fetched_at).toBeDefined();
  });

  it("behind, ahead and diverged agree with the status the kit reports", async () => {
    for (const scenario of ["behind", "ahead", "diverged"] as const) {
      const b = await on(scenario);
      const status = await b.git.status();
      const o = await b.syncOverview.get();
      expect([scenario, o.ahead, o.behind]).toEqual([scenario, status.ahead, status.behind]);
      expect(o.outgoing).toHaveLength(status.ahead);
      expect(o.incoming).toHaveLength(status.behind);
    }
  });

  it("diverged: a base, and the touched files only when both sides changed", async () => {
    const o = await (await on("diverged")).syncOverview.get();
    expect(o.base).toBeDefined();
    const ahead = await (await on("ahead")).syncOverview.get();
    expect(ahead.touched_both).toEqual([]);
  });

  it("no upstream: no numbers", async () => {
    const o = await (await on("unpublished")).syncOverview.get();
    expect(o.upstream).toBeUndefined();
    expect([o.ahead, o.behind]).toEqual([0, 0]);
  });

  it("against: the two sides of any pair, swapped the other way round", async () => {
    const b = await on("diverged");
    const a = await b.syncOverview.get("main", "origin/main");
    const c = await b.syncOverview.get("origin/main", "main");
    expect([c.ahead, c.behind]).toEqual([a.behind, a.ahead]);
    await expect(b.syncOverview.get("main", "no-such-branch")).rejects.toThrow(/not a branch/);
  });

  it("the long state keeps the totals and lists 200", async () => {
    const b = await on("clean");
    b.syncOverview.big = 1000;
    const o = await b.syncOverview.get();
    expect([o.ahead, o.behind, o.outgoing.length, o.incoming.length]).toEqual([1000, 1000, 200, 200]);
    expect(new Set(o.incoming.map((c) => c.id)).size).toBe(200);
  });
});

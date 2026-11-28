// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { demoRadar, MockRadar } from "../commands/mock/radar";
import { attention, mergeAction, plainName, summary, targetLabel, targetName } from "./radar-state.svelte";

describe("radar wording", () => {
  const [up, main, pr] = demoRadar(1).forecasts as [never, never, never];

  it("names the other side in plain words", () => {
    expect(targetName(up)).toBe("origin/feature/login");
    expect(plainName(main)).toBe("main");
    expect(targetName(pr)).toBe("pull request #12");
    expect(targetLabel({ kind: "pull-request", number: 3, title: "" })).toBe("Pull request #3");
  });

  it("says what a merge would do in one sentence", () => {
    expect(summary(up)).toBe("Up to date with origin/feature/login.");
    expect(summary(main)).toBe("2 files collide with main.");
    expect(summary({ ...(main as object), conflicts: 1 } as never)).toBe("1 file collides with main.");
    expect(summary(pr)).toBe("Merges cleanly with pull request #12.");
    expect(summary({ ...(pr as object), fast_forward: true } as never)).toBe("pull request #12 can be taken over without a merge.");
  });

  it("merges the short ref, or a pull request's review ref", () => {
    expect(mergeAction(main)).toEqual({ action: "merge", from: "origin/main" });
    expect(mergeAction(pr)).toEqual({ action: "merge", from: "refs/repotailor/review/github/12" });
  });

  it("puts conflicts first and leaves quiet targets out", () => {
    expect(attention(demoRadar(1)).map((f) => f.reference)).toEqual(["refs/remotes/origin/main"]);
    expect(attention(null)).toEqual([]);
  });

  it("the mock computes again with a new time", async () => {
    const m = new MockRadar();
    m.result = demoRadar(5);
    expect((await m.get()).computed).toBe(5);
    expect((await m.refresh()).computed).toBeGreaterThan(5);
  });
});

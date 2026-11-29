// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// `pull-rebase` on the mock goes to the rebase mock: a plan with the words of a rebase, the same
// blocks as `pull`, and after applying the branch contains the upstream.

import type { MockGitScenario } from "@tailor-kit/git-ui/mock";
import { describe, expect, it } from "vitest";

import { MockBackend } from "../mock";

async function on(scenario: MockGitScenario) {
  const b = new MockBackend({ scenario });
  await b.git.status();
  return b;
}

describe("mock pull-rebase", () => {
  it("plans like pull, in the words of a rebase", async () => {
    const plan = await (await on("behind")).git.plan({ action: "pull-rebase" });
    expect(plan.blocked).toBeUndefined();
    expect(plan.action).toEqual({ action: "pull-rebase" });
    expect(plan.steps.join(" ")).toMatch(/puts your commits on top/);
  });

  it("blocks where pull blocks", async () => {
    const plan = await (await on("no-remote")).git.plan({ action: "pull-rebase" });
    expect(plan.blocked).toBeDefined();
  });

  it("applied on a branch that is behind, the branch moves to the upstream", async () => {
    const b = await on("behind");
    const result = await b.git.apply({ action: "pull-rebase" });
    expect(result.reload).toBe(true);
    expect((await b.git.status()).behind).toBe(0);
  });
});

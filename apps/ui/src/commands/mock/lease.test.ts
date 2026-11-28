// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The mock's force push follows the rules of `rpt_app::lease` (crates/rpt-app/tests/lease.rs):
// the plan lists what the server loses and needs the lease, a protected branch is never force
// pushed, a push is refused once the server moved, and the patterns are checked.

import { describe, expect, it } from "vitest";

import { MockBackend } from "../mock";
import { protectedGlob } from "./lease";

async function rewritten() {
  const b = new MockBackend();
  await b.git.setIdentity({ name: "Ada", email: "ada@example.org" });
  await b.git.status();
  b.lease.seedRewritten();
  return b;
}

describe("mock force push", () => {
  it("globs stop at slashes", () => {
    expect(protectedGlob("release/*", "release/1.0")).toBe(true);
    expect(protectedGlob("release/*", "release/1.0/hotfix")).toBe(false);
    expect(protectedGlob("main", "main2")).toBe(false);
  });

  it("plans with the lease and the commits the server loses, then pushes", async () => {
    const b = await rewritten();
    const plan = await b.lease.plan({ expect: "" });
    expect(plan.branch).toBe("feature/login");
    expect(plan.plan.blocked).toBeUndefined();
    expect(plan.integrated).toBe(true);
    expect(plan.overwritten.map((c) => c.summary)).toEqual(["Add login"]);
    expect(plan.expect).not.toBe(plan.local);
    await expect(b.lease.push({ expect: "" })).rejects.toThrow("Plan the force push first");
    const done = await b.lease.push({ expect: plan.expect });
    expect(done.operation.action).toBe("force-push");
    expect((await b.lease.plan({ expect: "" })).plan.blocked?.reason).toBe("nothing-to-do");
  });

  it("refuses a stale lease and a protected branch", async () => {
    const b = await rewritten();
    const plan = await b.lease.plan({ expect: "" });
    const stale = { ...plan, expect: plan.local };
    await expect(b.lease.push({ expect: stale.expect })).rejects.toThrow();
    await b.lease.setProtected({ patterns: ["feature/*"], source: "repository" });
    const blocked = await b.lease.plan({ expect: plan.expect });
    expect(blocked.plan.blocked?.reason).toBe("protected");
    await expect(b.lease.push({ expect: plan.expect })).rejects.toThrow("is protected");
    await expect(b.lease.setProtected({ patterns: ["bad pattern"], source: "repository" })).rejects.toThrow("cannot be a pattern");
    expect((await b.lease.setProtected({ patterns: [], source: "default" })).patterns).toEqual(["main", "master", "release/*"]);
  });
});

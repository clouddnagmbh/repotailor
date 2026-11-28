// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { MockBackend } from "../mock";
import { MAX_DRY_RUNS } from "./dryrun";

async function state(b: MockBackend) {
  const [refs, copy] = await Promise.all([b.git.refs(), b.git.workingCopy()]);
  return JSON.stringify([refs.map((r) => [r.full, r.target]), copy]);
}

/** The showcase has local changes and every branch merged: a reset that keeps the changes works. */
const RESET = { action: "reset", target: "HEAD~1", mode: "keep-changes" } as const;

describe("mock dry run", () => {
  it("shows the result and changes nothing, accepting applies it", async () => {
    const b = new MockBackend();
    const before = await state(b);
    const dry = await b.dryRun.run(RESET);
    expect(dry.id).not.toBe("");
    expect(dry.refs.length).toBeGreaterThan(0);
    expect(dry.graph.commits.length).toBeGreaterThan(0);
    expect(await state(b)).toBe(before);
    for (const f of dry.files) await b.dryRun.fileDiff(dry.id, f.path);
    const done = await b.dryRun.accept(dry.id);
    expect(done.operation.action).toBe("accept-dry-run");
    expect(await state(b)).not.toBe(before);
    await expect(b.dryRun.accept(dry.id)).rejects.toMatchObject({ kind: "not-found" });
  });

  it("refuses a changed repository, keeps at most 8, discards", async () => {
    const b = new MockBackend();
    const dry = await b.dryRun.run(RESET);
    await b.git.apply({ action: "create-branch", name: "newer", start: "HEAD" });
    await expect(b.dryRun.accept(dry.id)).rejects.toMatchObject({ kind: "git" });
    for (let i = 0; i < MAX_DRY_RUNS + 2; i++) await b.dryRun.run(RESET);
    expect(b.dryRun.ids.length).toBe(MAX_DRY_RUNS);
    const last = b.dryRun.ids.at(-1)!;
    await b.dryRun.discard(last);
    expect(b.dryRun.ids).not.toContain(last);
    await expect(b.dryRun.run({ action: "push" })).rejects.toMatchObject({ kind: "unsupported" });
  });

  it("shows a blocked plan without keeping it", async () => {
    const b = new MockBackend();
    const current = (await b.git.branches()).find((x) => x.current)!.name;
    const dry = await b.dryRun.run({ action: "delete-branch", name: current });
    expect(dry.blocked).toBeDefined();
    expect(dry.id).toBe("");
  });
});

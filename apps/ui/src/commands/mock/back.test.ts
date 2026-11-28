// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The mock keeps the rules of rpt_app::back (crates/rpt-app/tests/back.rs).

import { describe, expect, it } from "vitest";

import { BackendError } from "../backend";
import { MockBackend } from "../mock";

async function started() {
  const backend = new MockBackend({ scenario: "clean" });
  const here = (await backend.git.status()).branch!;
  await backend.git.createBranch("side", false);
  return { backend, here, other: "side" };
}

describe("MockBack follows rpt_app::back", () => {
  it("has nothing to go back to before the first switch", async () => {
    const { backend } = await started();
    expect(await backend.back.previous()).toBeNull();
    await expect(backend.back.switchBack()).rejects.toBeInstanceOf(BackendError);
  });

  it("goes back to the branch left, and back again to where it started", async () => {
    const { backend, here, other } = await started();
    await backend.git.checkout(other);
    expect(await backend.back.previous()).toMatchObject({ name: here, detached: false, exists: true });
    await backend.back.switchBack();
    expect((await backend.git.status()).branch).toBe(here);
    expect((await backend.back.previous())?.name).toBe(other);
    await backend.back.switchBack();
    expect((await backend.git.status()).branch).toBe(other);
  });

  it("sees switches made with an action and by creating a branch", async () => {
    const { backend, here } = await started();
    await backend.git.createBranch("topic", true);
    expect((await backend.back.previous())?.name).toBe(here);
    await backend.back.switchBack();
    expect((await backend.git.status()).branch).toBe(here);
  });
});

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand D: `GitApi.verify` reaches `git_verify` with the argument name of the Rust handler.

import { describe, expect, it } from "vitest";

import { TauriBackend, type Command } from "../backend";

describe("signing (strand D)", () => {
  it("verify calls git_verify with { oids } and returns the checks", async () => {
    const calls: [Command, Record<string, unknown> | undefined][] = [];
    const backend = new TauriBackend(async (cmd, args) => {
      calls.push([cmd, args]);
      return [{ oid: "a", state: "good" }];
    });
    expect(await backend.git.verify(["a"])).toEqual([{ oid: "a", state: "good" }]);
    expect(calls).toEqual([["git_verify", { oids: ["a"] }]]);
  });
});

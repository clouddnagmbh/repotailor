// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `ConflictRadarApi` (wave 2, strand D): a fixed demo radar for the browser harness and
// Playwright. The branch `feature/login` collides with `main` in two files (one of them with a
// local change in the way), merges cleanly with an open pull request and is up to date with its
// upstream. `refresh` computes "again" (same forecasts, new time); `MockRadar.result` can be
// replaced (unit tests, other scenarios).

import type { ConflictRadarApi } from "../backend";
import type { ConflictRadar } from "../types";

const OURS = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
const MAIN = "f00dfeedbeef0011223344556677889900aabbcc";
const PR = "0badc0de0badc0de0badc0de0badc0de0badc0de";
const BASE = "1234567890abcdef1234567890abcdef12345678";

export function demoRadar(computed = Math.floor(Date.now() / 1000)): ConflictRadar {
  return {
    branch: "feature/login",
    computed,
    pending: false,
    forecasts: [
      {
        target: { kind: "upstream" },
        reference: "refs/remotes/origin/feature/login",
        ours: OURS,
        theirs: OURS,
        base: OURS,
        up_to_date: true,
        fast_forward: false,
        files: [],
        conflicts: 0,
      },
      {
        target: { kind: "default-branch" },
        reference: "refs/remotes/origin/main",
        ours: OURS,
        theirs: MAIN,
        base: BASE,
        up_to_date: false,
        fast_forward: false,
        files: [
          { path: "/README.md", semantic: false, clean: 1, conflicts: ["lines 3-9"] },
          { path: "/package.json", semantic: false, clean: 2, conflicts: [] },
          { path: "/src/login.ts", semantic: false, clean: 1, conflicts: ["lines 12-20", "lines 41-47"] },
        ],
        conflicts: 2,
        uncommitted: ["/README.md"],
      },
      {
        target: { kind: "pull-request", number: 12, title: "Rework the session store" },
        reference: "refs/repotailor/review/github/12",
        ours: OURS,
        theirs: PR,
        base: BASE,
        up_to_date: false,
        fast_forward: false,
        files: [{ path: "/src/session.ts", semantic: false, clean: 3, conflicts: [] }],
        conflicts: 0,
      },
    ],
  };
}

export class MockRadar implements ConflictRadarApi {
  result: ConflictRadar = demoRadar();

  async get(): Promise<ConflictRadar> {
    return structuredClone(this.result);
  }
  async refresh(): Promise<ConflictRadar> {
    this.result = { ...this.result, computed: Math.floor(Date.now() / 1000), pending: false };
    return this.get();
  }
}

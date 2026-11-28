// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `BranchesApi` (wave 8, strand B; interface): fixed example rows in the order of the
// switcher without input (the previous branch, recent ones, local by last commit, remote
// branches). Strand B replaces it with rows computed from the mock Git.

import type { BranchesApi } from "../backend";
import type { BranchOverview } from "../types";

const NOW = 1_700_000_000;
const DAY = 86_400;

export class MockBranches implements BranchesApi {
  async list(): Promise<BranchOverview[]> {
    return [
      { name: "main", kind: "local", upstream: "origin/main", ahead: 0, behind: 0, last_used: NOW - 3_600, last_commit: { unix: NOW - 7_200, author: "Ada Lovelace" }, current: true },
      { name: "feature/login", kind: "local", upstream: "origin/feature/login", ahead: 2, behind: 1, parked: 3, last_used: NOW - DAY, last_commit: { unix: NOW - DAY, author: "Grace Hopper" }, current: false },
      { name: "fix/typo", kind: "local", ahead: 1, behind: 0, last_used: NOW - 4 * DAY, last_commit: { unix: NOW - 4 * DAY, author: "Ada Lovelace" }, current: false },
      { name: "old/experiment", kind: "local", ahead: 0, behind: 0, last_commit: { unix: NOW - 41 * DAY, author: "Alan Turing" }, current: false },
      { name: "origin/feature/search", kind: "remote", ahead: 0, behind: 0, last_commit: { unix: NOW - 2 * DAY, author: "Grace Hopper" }, current: false },
    ];
  }
}

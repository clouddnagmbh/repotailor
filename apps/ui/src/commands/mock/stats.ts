// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `StatsApi` (wave 8, strand E; interface): fixed example numbers, sorted by name or
// path as the core's are. Strand E replaces it with numbers from the mock Git.

import type { StatsApi } from "../backend";
import type { ActivityStats, AuthorStats, ChurnStats } from "../types";

const NOW = 1_700_000_000;

export class MockStats implements StatsApi {
  async activity(): Promise<ActivityStats> {
    return {
      total: 9,
      days: [
        { day: "2023-11-12", commits: 2 },
        { day: "2023-11-13", commits: 4 },
        { day: "2023-11-14", commits: 3 },
      ],
      weekdays: [4, 3, 0, 0, 0, 0, 2],
      hours: Array.from({ length: 24 }, (_, h) => (h === 9 ? 5 : h === 14 ? 4 : 0)),
      first: NOW - 2 * 86_400,
      last: NOW,
    };
  }

  async authors(): Promise<AuthorStats> {
    return {
      total: 9,
      authors: [
        { name: "Ada Lovelace", email: "ada@example.org", commits: 5 },
        { name: "Alan Turing", email: "alan@example.org", commits: 1 },
        { name: "Grace Hopper", email: "grace@example.org", commits: 3 },
      ],
    };
  }

  async churn(): Promise<ChurnStats> {
    return {
      files: [
        { path: "/README.md", commits: 2, added: 12, removed: 3, last_change: NOW - 86_400 },
        { path: "/src/lib.rs", commits: 6, added: 140, removed: 52, last_change: NOW - 3_600 },
        { path: "/src/login.rs", commits: 3, added: 61, removed: 9, last_change: NOW - 7_200 },
      ],
    };
  }
}

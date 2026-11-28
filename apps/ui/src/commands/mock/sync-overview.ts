// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `SyncOverviewApi` (wave 8, strand D; interface): one diverged example (two commits
// ahead, three behind, one file touched on both sides). Strand D replaces it with numbers from
// the mock Git and the other states of the sync cluster (nothing to do, only behind, only ahead,
// no upstream).

import type { SyncOverviewApi } from "../backend";
import type { SyncOverview } from "../types";

const NOW = 1_700_000_000;

export class MockSyncOverview implements SyncOverviewApi {
  async get(branch?: string): Promise<SyncOverview> {
    return {
      branch: branch ?? "main",
      upstream: `origin/${branch ?? "main"}`,
      ahead: 2,
      behind: 3,
      incoming: [
        { id: "c3".padEnd(40, "3"), summary: "Fix the login redirect", author: "Grace Hopper", unix: NOW - 3_600 },
        { id: "c2".padEnd(40, "2"), summary: "Add the session timeout", author: "Grace Hopper", unix: NOW - 7_200 },
        { id: "c1".padEnd(40, "1"), summary: "Update the lockfile", author: "Alan Turing", unix: NOW - 86_400 },
      ],
      outgoing: [
        { id: "a2".padEnd(40, "b"), summary: "Rename the config key", author: "Ada Lovelace", unix: NOW - 1_800 },
        { id: "a1".padEnd(40, "a"), summary: "Add a test for the parser", author: "Ada Lovelace", unix: NOW - 5_400 },
      ],
      base: "4f4a40b".padEnd(40, "0"),
      touched_both: ["/src/login.rs"],
      fetched_at: NOW - 12,
    };
  }
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand E: `StatsApi` on the Tauri commands of apps/desktop/src-tauri/src/stats.rs.

import type { StatsApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function statsApi(call: Call): StatsApi {
  return {
    activity: (query) => call("stats_activity", { query: query ?? {} }),
    authors: (query) => call("stats_authors", { query: query ?? {} }),
    churn: (query) => call("stats_churn", { query: query ?? {} }),
    tabActivity: (tab) => call("stats_tab_activity", { tab }),
    cancel: () => call("stats_cancel"),
  };
}

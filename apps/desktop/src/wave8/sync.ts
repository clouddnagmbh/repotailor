// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand D: `SyncOverviewApi` on the Tauri command of apps/desktop/src-tauri/src/overview.rs.

import type { SyncOverviewApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function syncOverviewApi(call: Call): SyncOverviewApi {
  return {
    get: (branch, against) => call("sync_overview", { branch: branch ?? null, against: against ?? null }),
  };
}

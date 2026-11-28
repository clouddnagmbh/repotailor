// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 4, strand B: `MaintenanceApi` on the Tauri commands of apps/desktop/src-tauri/src/maintenance.rs.

import type { MaintenanceApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function maintenanceApi(call: Call): MaintenanceApi {
  return {
    branches: (staleDays) => call("maintenance_branches", { staleDays: staleDays ?? null }),
    largeFiles: (query) => call("maintenance_large_files", { query }),
    health: () => call("maintenance_health"),
    cleanupPlan: (request) => call("maintenance_cleanup_plan", { request }),
    cleanup: (request) => call("maintenance_cleanup", { request }),
  };
}

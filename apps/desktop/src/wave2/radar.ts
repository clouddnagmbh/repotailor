// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand D: `ConflictRadarApi` on the Tauri commands `radar_*` (crates/rpt-app/src/radar.rs).

import type { ConflictRadarApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function radarApi(call: Call): ConflictRadarApi {
  return {
    get: () => call("radar_get"),
    refresh: () => call("radar_refresh"),
  };
}

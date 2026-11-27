// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Strand D: `ConflictRadarApi` on the Tauri commands `radar_*` (crates/gt-app/src/radar.rs).

import type { ConflictRadarApi } from "@gittailor/ui/backend";

import type { Call } from "../backend";

export function radarApi(call: Call): ConflictRadarApi {
  return {
    get: () => call("radar_get"),
    refresh: () => call("radar_refresh"),
  };
}

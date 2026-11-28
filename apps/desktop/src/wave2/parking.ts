// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand E: `ParkingApi` on the Tauri commands `parking_*` (crates/rpt-app/src/parking.rs).

import type { ParkingApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function parkingApi(call: Call): ParkingApi {
  return {
    list: () => call("parking_list"),
    switch: (target) => call("parking_switch", { target }),
    unpark: (branch) => call("parking_unpark", { branch }),
    drop: (branch) => call("parking_drop", { branch }),
    settings: () => call("parking_settings"),
    setSettings: (settings) => call("parking_set_settings", { settings }),
  };
}

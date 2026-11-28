// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand A: `TimeMachineApi` on the Tauri commands `tm_*` (crates/rpt-app/src/timemachine.rs).

import type { TimeMachineApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function timeMachineApi(call: Call): TimeMachineApi {
  return {
    timeline: (query) => call("tm_timeline", { query }),
    snapshot: () => call("tm_snapshot"),
    restorePlan: (point) => call("tm_restore_plan", { point }),
    restore: (point) => call("tm_restore", { point }),
    settings: () => call("tm_settings"),
    setSettings: (settings) => call("tm_set_settings", { settings }),
    recovery: () => call("tm_recovery"),
    resolveRecovery: (choice) => call("tm_resolve_recovery", { choice }),
    fileDiff: (point, path) => call("tm_file_diff", { point, path }),
  };
}

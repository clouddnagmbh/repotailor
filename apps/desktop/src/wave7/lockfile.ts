// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 7, strand E: `LockfileApi` on the Tauri commands of apps/desktop/src-tauri/src/lockfile.rs.

import type { LockfileApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function lockfileApi(call: Call): LockfileApi {
  return {
    conflicted: () => call("lockfile_conflicted"),
    plan: (path) => call("lockfile_plan", { path }),
    regenerate: (plan) => call("lockfile_regenerate", { plan }),
  };
}

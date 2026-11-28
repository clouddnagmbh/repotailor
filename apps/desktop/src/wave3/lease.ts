// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand B: `ForcePushApi` on the Tauri commands of apps/desktop/src-tauri/src/lease.rs.

import type { ForcePushApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function leaseApi(call: Call): ForcePushApi {
  return {
    protected: () => call("lease_protected"),
    setProtected: (branches) => call("lease_set_protected", { branches }),
    plan: (request) => call("lease_plan", { request }),
    push: (request) => call("lease_push", { request }),
  };
}

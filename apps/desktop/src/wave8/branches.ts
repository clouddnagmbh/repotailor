// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand B: `BranchesApi` on the Tauri command of apps/desktop/src-tauri/src/overview.rs.

import type { BranchesApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function branchesApi(call: Call): BranchesApi {
  return {
    list: () => call("branches_list"),
  };
}

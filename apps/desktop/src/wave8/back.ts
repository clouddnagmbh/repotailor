// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8: `BackApi` on the Tauri commands of apps/desktop/src-tauri/src/back.rs.

import type { BackApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function backApi(call: Call): BackApi {
  return {
    previous: () => call("git_previous_branch"),
    switchBack: () => call("git_switch_back"),
  };
}

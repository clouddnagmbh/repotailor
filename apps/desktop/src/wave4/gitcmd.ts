// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 4, strand A: `GitCommandApi` on the Tauri commands of apps/desktop/src-tauri/src/gitcmd.rs.

import type { GitCommandApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function gitCommandApi(call: Call): GitCommandApi {
  return {
    parse: (text) => call("gitcmd_parse", { text }),
    plan: (step) => call("gitcmd_plan", { step }),
    run: (step) => call("gitcmd_run", { step }),
    commandFor: (action) => call("gitcmd_command_for", { action }),
  };
}

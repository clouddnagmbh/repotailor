// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 4, strand D: `TeamRulesApi` on the Tauri commands of apps/desktop/src-tauri/src/team.rs.

import type { TeamRulesApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function teamApi(call: Call): TeamRulesApi {
  return {
    rules: () => call("team_rules"),
    checkCommit: (message, branch) => call("team_check_commit", { message, branch: branch ?? null }),
    trustHooks: (hash) => call("team_trust_hooks", { hash }),
    init: (rules) => call("team_init", { rules }),
  };
}

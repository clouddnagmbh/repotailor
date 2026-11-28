// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand C: `StacksApi` on the Tauri commands of apps/desktop/src-tauri/src/stacks.rs.

import type { StacksApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function stacksApi(call: Call): StacksApi {
  return {
    list: () => call("stacks_list"),
    track: (branch, parent) => call("stacks_track", { branch, parent }),
    untrack: (branch) => call("stacks_untrack", { branch }),
    create: (name, parent) => call("stacks_create", { name, parent }),
    restackPlan: (from) => call("stacks_restack_plan", { from }),
    restack: (from) => call("stacks_restack", { from }),
    push: (branch) => call("stacks_push", { branch }),
    pullRequests: (branch) => call("stacks_pull_requests", { branch }),
    flowConfig: () => call("flow_config"),
    flowInit: (config) => call("flow_init", { config }),
    flowStart: (request) => call("flow_start", { request }),
    flowFinish: (request) => call("flow_finish", { request }),
  };
}

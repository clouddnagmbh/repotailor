// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand C: `WorkspaceApi` on the Tauri commands `repos_*` (crates/rpt-app/src/workspace.rs).

import type { WorkspaceApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function workspaceApi(call: Call): WorkspaceApi {
  return {
    summary: (id) => call("repos_summary", { id }),
    worktrees: (id) => call("repos_worktrees", { id }),
    recent: () => call("repos_recent"),
    fetchIssues: () => call("repos_fetch_issues"),
    syncSettings: () => call("repos_sync_settings"),
    setSyncSettings: (settings) => call("repos_set_sync_settings", { settings }),
    clone: (request) => call("repos_clone", { request }),
    init: () => call("repos_init"),
  };
}

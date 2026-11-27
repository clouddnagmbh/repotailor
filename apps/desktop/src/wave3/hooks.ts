// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 3, strand F: `HooksApi` on the Tauri commands of apps/desktop/src-tauri/src/hooks.rs.

import type { HooksApi } from "@gittailor/ui/backend";

import type { Call } from "../backend";

export function hooksApi(call: Call): HooksApi {
  return {
    environment: () => call("hooks_environment"),
    list: () => call("hooks_list"),
    runs: () => call("hooks_runs"),
    cancel: (run) => call("hooks_cancel", { run }),
    skipNext: (skip) => call("hooks_skip_next", { skip }),
    tools: () => call("tools_list"),
    diff: (path, from, tool) => call("tools_diff", { path, from: from ?? null, tool: tool ?? null }),
    merge: (path, tool) => call("tools_merge", { path, tool: tool ?? null }),
    open: (target, path) => call("tools_open", { target, path: path ?? null }),
  };
}

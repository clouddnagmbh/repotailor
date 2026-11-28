// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand A: `RebaseApi` on the Tauri commands of apps/desktop/src-tauri/src/rebase.rs.

import type { RebaseApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function rebaseApi(call: Call): RebaseApi {
  return {
    todo: (request) => call("rebase_todo", { request }),
    preview: (request) => call("rebase_preview", { request }),
    progress: () => call("rebase_progress"),
    start: (request) => call("rebase_start", { request }),
    continue: (message) => call("rebase_continue", { message: message ?? null }),
    skip: () => call("rebase_skip"),
    abort: () => call("rebase_abort"),
    pull: () => call("rebase_pull"),
  };
}

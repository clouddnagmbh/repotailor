// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand D: `SubmodulesApi` on the Tauri commands of apps/desktop/src-tauri/src/submodules.rs.

import type { SubmodulesApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function submodulesApi(call: Call): SubmodulesApi {
  return {
    list: () => call("submodules_list"),
    update: (update) => call("submodules_update", { update }),
    add: (add) => call("submodules_add", { add }),
    remove: (path) => call("submodules_remove", { path }),
    commitPointer: (paths, message) => call("submodules_commit", { paths, message }),
    sparse: () => call("sparse_get"),
    setSparse: (sparse) => call("sparse_set", { sparse }),
    addWorktree: (add) => call("worktrees_add", { add }),
    removeWorktree: (name, force) => call("worktrees_remove", { name, force }),
  };
}

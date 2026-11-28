// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand B: the index methods of `GitApi` on the Tauri commands `git_index_diff`, `git_stage`,
// `git_unstage`, `git_stage_patch`, `git_unstage_patch`, `git_discard_patch`
// (apps/desktop/src-tauri/src/staging.rs), plus `restoreDiscard` on `git_restore_discard`
// (`StagingGit` in apps/ui/src/staging/api.ts). Argument names are those of the Rust handlers.

import type { GitApi } from "@tailor-kit/git-ui/api";

import type { Call } from "../backend";

export function stagingGit(call: Call): Partial<GitApi> & { restoreDiscard(path: string): Promise<void> } {
  return {
    indexDiff: (path, side) => call("git_index_diff", { path, side }),
    stage: (paths) => call("git_stage", { paths }),
    unstage: (paths) => call("git_unstage", { paths }),
    stagePatch: (patch) => call("git_stage_patch", { patch }),
    unstagePatch: (patch) => call("git_unstage_patch", { patch }),
    discardPatch: (patch) => call("git_discard_patch", { patch }),
    restoreDiscard: (path) => call("git_restore_discard", { path }),
  };
}

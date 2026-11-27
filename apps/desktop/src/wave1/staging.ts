// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Strand B: the index methods of `GitApi` on the Tauri commands `git_index_diff`, `git_stage`,
// `git_unstage`, `git_stage_patch`, `git_unstage_patch`, `git_discard_patch`
// (apps/desktop/src-tauri/src/staging.rs). Interface commit: none wired; the strand fills this in,
// takes the methods out of the refusing test, and wires them with the argument names of the Rust
// handlers (`{ path, side }`, `{ paths }`, `{ patch }`).

import type { GitApi } from "@tailor-kit/git-ui/api";

import type { Call } from "../backend";

export function stagingGit(_call: Call): Partial<GitApi> {
  return {};
}

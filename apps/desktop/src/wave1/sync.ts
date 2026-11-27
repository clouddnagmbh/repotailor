// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Strand F: the commit, push, pull, conflict, identity, credentials, scan and config methods of
// `GitApi`, `plan`/`apply`/`undo`, and the review token and pull request methods of `ReviewApi`, on
// the Tauri commands of apps/desktop/src-tauri/src/sync.rs (`git_plan`, `git_apply`, `git_undo`,
// `git_commit`, `git_commit_staged`, `git_checkout`, `git_create_branch`, `git_push`, `git_pull`,
// `git_conflict`, `git_resolve`, `git_resolve_text`, `git_identity`, `git_set_identity`,
// `git_has_credentials`, `git_set_credentials`, `git_delete_credentials`, `git_scan`, `git_config`,
// `review_*`). Interface commit: none wired; the strand fills this in and takes the methods out of
// the refusing test.

import type { GitApi, ReviewApi } from "@tailor-kit/git-ui/api";

import type { Call } from "../backend";

export function syncGit(_call: Call): Partial<GitApi> {
  return {};
}

export function syncReview(_call: Call): Partial<ReviewApi> {
  return {};
}

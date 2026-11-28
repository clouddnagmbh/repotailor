// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// What RepoTailor adds to `GitApi` for the staging view (wave 1, strand B): bringing back what a
// discard removed. Both backends carry it on `git` as an extra method; the view feature-detects it
// with `restoreDiscardOf` so a backend without it simply offers no "Restore" button.

import type { GitApi } from "@tailor-kit/git-ui/api";

export interface StagingGit {
  /** Puts the lines the last discard in `path` removed back into the working file. The file as it
   *  is now is kept first (backup ref and journal entry of the `RestoreFiles` action). */
  restoreDiscard(path: string): Promise<void>;
}

export function restoreDiscardOf(git: GitApi): ((path: string) => Promise<void>) | null {
  const extra = git as GitApi & Partial<StagingGit>;
  return typeof extra.restoreDiscard === "function" ? (path) => extra.restoreDiscard!(path) : null;
}

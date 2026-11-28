// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand A: what the status bar says about an operation. The core writes a summary for
// each operation ("Committed “Fix login” on main."); when it has only a generic one, the action
// names what happened. The sentence never says "the repository was changed": it says what.

import type { Operation } from "../commands/types";

const BY_ACTION: Record<string, string> = {
  commit: "Committed",
  amend: "Changed the last commit",
  checkout: "Switched branch",
  switch: "Switched branch",
  "switch-parked": "Switched branch, changes parked",
  "create-branch": "Created a branch",
  "delete-branch": "Deleted a branch",
  "rename-branch": "Renamed a branch",
  merge: "Merged",
  pull: "Pulled",
  push: "Pushed",
  publish: "Published the branch",
  fetch: "Fetched",
  stage: "Staged changes",
  unstage: "Unstaged changes",
  discard: "Discarded changes (a copy is kept)",
  stash: "Parked changes",
  unstash: "Brought back parked changes",
  "cherry-pick": "Cherry-picked a commit",
  revert: "Reverted a commit",
  reset: "Moved the branch",
  rebase: "Rebased",
  "create-tag": "Created a tag",
  "delete-tag": "Deleted a tag",
  undo: "Undid the last action",
  redo: "Did it again",
  restore: "Restored an earlier state",
};

const GENERIC = /^(changed the repository|done)\.?$/i;

/** One plain sentence for the operation, as the status bar shows it before "Undo". */
export function feedbackText(op: Pick<Operation, "action" | "summary">): string {
  const summary = op.summary.trim();
  if (summary !== "" && !GENERIC.test(summary)) return summary;
  return BY_ACTION[op.action] ?? "Changed the repository";
}

/** `2 min ago`, `just now`, `3 h ago`, `5 d ago` for the clock of the time machine. */
export function ago(unix: number, now: number = Math.floor(Date.now() / 1000)): string {
  const s = Math.max(0, now - unix);
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86_400) return `${Math.floor(s / 3600)} h ago`;
  return `${Math.floor(s / 86_400)} d ago`;
}

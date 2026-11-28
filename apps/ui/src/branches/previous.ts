// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// "Switch back to the previous branch" (docs/wellen/welle-8.md, section 6): the operation comes
// from the strand `wave8/back` (`git_previous_branch`, `git_switch_back`, `Backend.back`). Until
// that strand is merged this adapter keeps the switcher independent of it: with `Backend.back`
// present the switcher asks it, without, the first row of `branches_list` carries `previous`
// (computed from the reflog of `HEAD`, the same answer `git switch -` gives) and switching to it
// is the ordinary `switch` action, which has plan, backup and undo like every other switch.

import type { Backend } from "../commands/backend";

/** What `wave8/back` adds to the backend (the shape its interface commit announces). */
export interface BackApi {
  /** The branch `git switch -` goes to; `null` when there is none. */
  previousBranch(): Promise<string | null>;
  /** The operation `switch -`; one plan, one backup, one undo. */
  switchBack(): Promise<unknown>;
}

export function backApi(backend: Backend): BackApi | null {
  const back = (backend as unknown as { back?: Partial<BackApi> }).back;
  return back && typeof back.previousBranch === "function" && typeof back.switchBack === "function" ? (back as BackApi) : null;
}

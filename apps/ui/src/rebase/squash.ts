// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// "Squash n commits" (wave 8, strand C) as a rebase request: everything since `parent` is picked in
// order; the selected commits are one pick (the oldest) followed by squashes.

import type { RebaseRequest, RebaseStep } from "../commands/types";

/** `order`: the commits since `parent`, oldest first; `picked`: the selected ones. */
export function squashRequest(parent: string, order: readonly string[], picked: ReadonlySet<string>, message: string): RebaseRequest {
  let seen = false;
  const steps: RebaseStep[] = order.map((commit) => {
    if (!picked.has(commit)) return { kind: "pick", commit };
    if (!seen) {
      seen = true;
      return { kind: "pick", commit };
    }
    return { kind: "squash", commit, message };
  });
  return { onto: parent, upstream: parent, steps };
}

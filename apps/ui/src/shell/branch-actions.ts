// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand A: the one place where the shell asks for "switch to this branch" (sidebar rows,
// the branch button of the context bar when the quick switcher is not registered). It uses the
// shortcut entry `branch-switcher` of the quick switcher when strand B registered one, else the
// kit's plan-first wizard; either way the switch is a core operation with plan and undo.

import { openGitWizard, type GitHost } from "@tailor-kit/git-ui";

import type { AppState } from "../state/app.svelte";

/** Opens the branch quick switcher; `false` when none is registered (the caller falls back). */
export function openBranchSwitcher(app: AppState): boolean {
  for (const entry of app.region("shortcut")) {
    if (entry.id === "branch-switcher" && entry.run(app) !== false) return true;
  }
  return false;
}

/** Switches to `target` (a branch name; a remote branch becomes a tracking branch in the wizard). */
export function switchBranch(host: GitHost, target: string): Promise<unknown> {
  return openGitWizard(host, { kind: "switch", preset: { target } });
}

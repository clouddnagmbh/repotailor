// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 4, strand A: paste a Git command: palette entry, explanation, plan or dry run, run, the command in every plan.
//
// "Paste Git command…" on the repository (and in the quick switcher, ⌘/Ctrl+P, where a typed line
// `git …` opens it with that line); pasting such a line outside a text field opens it as well.
// The dialog is `gitcmd/GitCommandDialog.svelte`. The command of every plan is shown by the kit's
// plan dialog (`GitPlan.command`, filled by `rpt_app::gitcmd::annotate`).

import type { ExtensionAction, GitExtension } from "@tailor-kit/git-ui";

import { bindGitCommand, openGitCommand } from "../gitcmd/open";
import type { ExtensionDeps } from "./index";

export function gitCommandExtension(deps: ExtensionDeps): GitExtension | null {
  const { app, views } = deps;
  bindGitCommand(app, views);
  return {
    id: "gitcmd",
    gitActions(_ctx, target): readonly ExtensionAction[] {
      if (target.kind !== "repository") return [];
      return [{ id: "paste", label: "Paste Git command…", icon: "code", run: () => openGitCommand(app) }];
    },
  };
}

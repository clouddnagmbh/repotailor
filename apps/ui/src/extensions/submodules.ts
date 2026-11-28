// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand D: submodules (state, init, update, add, remove, open as a tab, commit the new
// pointer), sparse checkout (cone folders), add and remove linked worktrees. The sidebar section
// "Submodules" (`submodules/SubmodulesSection.svelte`) lists them; the repository's actions open
// the view "Submodules and worktrees" (`submodules/manage`).

import type { GitExtension } from "@tailor-kit/git-ui";

import ManageView from "../submodules/ManageView.svelte";
import type { ExtensionDeps } from "./index";

export const SUBMODULES_VIEW = "submodules/manage";

export function submodulesExtension({ app, views }: ExtensionDeps): GitExtension | null {
  const show = () => views.open({ kind: "extension", id: SUBMODULES_VIEW, props: { app } });
  return {
    id: "submodules",
    gitActions: (_ctx, target) => {
      if (target.kind !== "repository") return [];
      return [{ id: "manage", label: "Submodules and worktrees…", icon: "folder", run: show }];
    },
    gitViews: () => [{ id: "manage", title: "Submodules and worktrees", icon: "folder", component: ManageView }],
  };
}

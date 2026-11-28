// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand C: stacked branches (the view `stacks/overview`: stack, restack with a preview,
// push the stack, PR chain) and Git-Flow, in the Git panel and in the menu of a branch.

import type { GitExtension } from "@tailor-kit/git-ui";

import StacksView from "../stacks/StacksView.svelte";
import { StacksStore } from "../stacks/stacks-state.svelte";
import type { ExtensionDeps } from "./index";

export const STACKS_VIEW = "stacks/overview";

export function stacksExtension({ app, views }: ExtensionDeps): GitExtension | null {
  const store = new StacksStore(app);
  const show = () => views.open({ kind: "extension", id: STACKS_VIEW, props: { store } });
  return {
    id: "stacks",
    gitViews: () => [{ id: "overview", title: "Stacked branches", icon: "branch", component: StacksView }],
    gitActions: (_ctx, target) => {
      if (target.kind === "repository") {
        return [
          { id: "stacks", label: "Stacked branches…", icon: "branch", run: show },
          { id: "flow", label: "Git-Flow…", icon: "branch", run: show },
        ];
      }
      if (target.kind === "ref" && target.ref.startsWith("refs/heads/")) {
        const name = target.ref.slice("refs/heads/".length);
        return [
          {
            id: "stack-on-top",
            label: `New branch on top of ${name}…`,
            icon: "branch",
            run: () => {
              store.parentHint = name;
              show();
            },
          },
        ];
      }
      return [];
    },
  };
}

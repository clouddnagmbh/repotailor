// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand B: "Force push with lease…" after a refused push of a rewritten branch, with its plan.
// A branch rewritten after its push (rebase, amend, reset) and its upstream went apart; the kit's
// push refuses that. When what the server has was in the branch once, the graph and the changes
// view say so and offer the force push: plan first (the commits the server loses, the lease, the
// backup), then the push, then ⌘/Ctrl+Z. Also on the repository and on every local branch.

import type { ExtensionAction, ExtensionHint, GitExtension } from "@tailor-kit/git-ui";

import ForcePushDialog from "../lease/ForcePushDialog.svelte";
import { LeaseState } from "../lease/lease-state.svelte";
import type { ExtensionDeps } from "./index";

export function leaseExtension(deps: ExtensionDeps): GitExtension | null {
  const { app } = deps;
  const state = new LeaseState(app);

  const open = async (branch?: string) => {
    const done = await app.showDialog({
      title: "Force push with lease",
      width: 560,
      component: ForcePushDialog,
      props: branch ? { backend: app.backend, branch } : { backend: app.backend },
    });
    if (done === true) await app.reload();
  };

  const action = (branch?: string): ExtensionAction => ({
    id: "force-push",
    label: "Force push with lease…",
    icon: "push",
    run: () => open(branch),
  });

  return {
    id: "lease",
    gitActions(_ctx, target): readonly ExtensionAction[] {
      if (target.kind === "repository") return [action()];
      if (target.kind === "ref" && target.ref.startsWith("refs/heads/")) return [action(target.ref.slice("refs/heads/".length))];
      return [];
    },
    gitHints(_ctx, target): readonly ExtensionHint[] {
      const plan = state.rewritten;
      if (!plan || (target.view !== "graph" && target.view !== "changes")) return [];
      const n = plan.overwritten.length;
      const shown = `${plan.remote}/${plan.remote_ref.replace(/^refs\/heads\//, "")}`;
      return [
        {
          id: `rewritten-${plan.branch}`,
          scope: "target",
          text: `You rewrote ${plan.branch} after pushing it: ${shown} still has ${n === 1 ? "the old commit" : `${n} old commits`}, so a normal push is refused.`,
          actions: [{ label: "Force push with lease…", run: () => open() }],
        },
      ];
    },
  };
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 2, strand A: the time machine through the kit's extension points: the timeline view
// (operations and snapshots, preview, restore), an action on the repository that opens it, and a
// hint at the top of the graph and the changes view after an operation was interrupted (the
// timeline also opens by itself then, when no other view is open).

import type { GitExtension } from "@tailor-kit/git-ui";

import TimelineView from "../timemachine/TimelineView.svelte";
import { bindTimeMachine, openTimeline, recoveryOf, resolveRecovery } from "../timemachine/state.svelte";
import type { ExtensionDeps } from "./index";

export function timeMachineExtension(deps: ExtensionDeps): GitExtension | null {
  bindTimeMachine(deps);
  return {
    id: "timemachine",
    gitViews: () => [{ id: "timeline", title: "Time machine", icon: "history", component: TimelineView }],
    gitActions: (_ctx, target) =>
      target.kind === "repository"
        ? [{ id: "timeline", label: "Time machine…", icon: "history", run: openTimeline }]
        : [],
    gitHints: (_ctx, target) => {
      if (target.view !== "graph" && target.view !== "changes") return [];
      const r = recoveryOf(target.repository);
      if (!r) return [];
      return [
        {
          id: `recovery-${r.id}`,
          text: `"${r.summary}" was interrupted. Go back to the state before it, or keep the repository as it is.`,
          scope: "target",
          actions: [
            { label: "Go back to before", run: () => resolveRecovery("back") },
            { label: "Keep as it is", run: () => resolveRecovery("keep") },
          ],
        },
      ];
    },
  };
}

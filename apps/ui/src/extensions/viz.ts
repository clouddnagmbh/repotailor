// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand E: the graphics and the entries that open them.
//
// - The view "Branch map" (`viz/map`, V1) and "Statistics" (`viz/stats`, V10), opened from the
//   repository's actions and the palette. The graphics inside the radar, time machine, stacks
//   and maintenance views belong to those views; the file tree, blame and diff graphics are the
//   kit's, switched on by `GitHost.viz` (state/git-host.ts).

import type { GitExtension } from "@tailor-kit/git-ui";

import { BranchMapStore } from "../viz/branchmap.svelte";
import BranchMapSection from "../viz/BranchMapSection.svelte";
import BranchMapView from "../viz/BranchMapView.svelte";
import { StatsStore } from "../stats/state.svelte";
import StatsView from "../stats/StatsView.svelte";
import type { ExtensionDeps } from "./index";

export const MAP_VIEW = "viz/map";
export const STATS_VIEW = "viz/stats";

export function vizExtension({ app, views }: ExtensionDeps): GitExtension | null {
  const map = new BranchMapStore(app);
  const openMap = () => views.open({ kind: "extension", id: MAP_VIEW, props: { store: map } });
  const openStats = () => views.open({ kind: "extension", id: STATS_VIEW, props: { store: new StatsStore(app) } });

  // The small map in the sidebar (rendered by the shell's sidebar region).
  app.regions.register("sidebar", { id: "branch-map", title: "Branch map", order: 200, when: (a) => a.activeTab !== null, component: BranchMapSection });

  return {
    id: "viz",
    gitActions: (_ctx, target) =>
      target.kind !== "repository"
        ? []
        : [
            { id: "branch-map", label: "Branch map", icon: "branch", run: openMap },
            { id: "stats", label: "Statistics", icon: "graph", run: openStats },
          ],
    gitViews: () => [
      { id: "map", title: "Branch map", icon: "branch", component: BranchMapView },
      { id: "stats", title: "Statistics", icon: "graph", component: StatsView },
    ],
  };
}

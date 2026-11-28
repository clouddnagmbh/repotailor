// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 2, strand E: parked changes per branch through the kit's extension points: the view
// "Parked changes" (list, bring back, drop), an action on the repository that opens it and a hint
// at the top of the graph and the changes view while something is parked.

import type { GitExtension } from "@tailor-kit/git-ui";

import ParkedView from "../parking/ParkedView.svelte";
import { ParkingStore } from "../parking/state.svelte";
import type { ExtensionDeps } from "./index";

export const PARKED_VIEW = "parking/list";

export function parkingExtension({ app, views }: ExtensionDeps): GitExtension | null {
  const store = new ParkingStore(app);
  const show = () => views.open({ kind: "extension", id: PARKED_VIEW, props: { store } });

  return {
    id: "parking",
    gitActions: (_ctx, target) =>
      target.kind === "repository" ? [{ id: "parked", label: "Parked changes…", icon: "stash", run: show }] : [],
    gitViews: () => [{ id: "list", title: "Parked changes", icon: "stash", component: ParkedView }],
    gitHints: (_ctx, target) => {
      if (target.view !== "graph" && target.view !== "changes") return [];
      const list = store.list(target.repository);
      if (!list || list.length === 0) return [];
      const names = list.map((p) => p.branch);
      const where = names.length === 1 ? names[0] : `${names[0]} and ${names.length - 1} more`;
      return [
        {
          id: "parked",
          text: `Changes are parked on ${where}. They come back when you switch back.`,
          scope: "target",
          actions: [{ label: "Show parked changes", run: show }],
        },
      ];
    },
  };
}

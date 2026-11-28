// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 2, strand D: the conflict radar in the Git views, through the kit's extension points.
//
// - The Git panel (repository actions): while a target collides, an inline action whose label is
//   the hint ("2 files collide with main"); it opens the view "Conflict radar". Otherwise the
//   view sits in the "More" menu.
// - The graph: a calm hint with the same sentence, "Show files" and "Try the merge…" (not above
//   the changes, where the hints about committing, such as a secret in an unpushed commit, come
//   first; the shell shows one hint per place).
// - The view "Conflict radar" (`radar/forecast`): every target with its files.
// - "Try the merge…" jumps into the merge's dry run: strand C's Git view `dryrun/preview` with
//   `props.action` = the merge (`{ action: "merge", from }`).

import type { GitExtension } from "@tailor-kit/git-ui";

import type { ConflictForecast } from "../commands/types";
import { attention, mergeAction, RadarStore, summary } from "../radar/radar-state.svelte";
import RadarView from "../radar/RadarView.svelte";
import type { ExtensionDeps } from "./index";

export const RADAR_VIEW = "radar/forecast";
/** Strand C's dry-run view; it runs `props.action` as a dry run and shows the preview. */
export const DRY_RUN_VIEW = "dryrun/preview";

export function radarExtension({ app, views }: ExtensionDeps): GitExtension | null {
  const store = new RadarStore(app);
  const tryMerge = (f: ConflictForecast) => views.open({ kind: "extension", id: DRY_RUN_VIEW, props: { action: mergeAction(f) } });
  const show = () => views.open({ kind: "extension", id: RADAR_VIEW, props: { store, tryMerge } });

  return {
    id: "radar",
    gitActions: (_ctx, target) => {
      if (target.kind !== "repository") return [];
      const first = attention(store.get(target.repository))[0];
      if (first) {
        return [{ id: "collisions", label: summary(first).replace(/\.$/, ""), icon: first.conflicts > 0 ? "warning" : "info", inline: true, run: show }];
      }
      return [{ id: "radar", label: "Conflict radar", icon: "merge", run: show }];
    },
    gitViews: () => [{ id: "forecast", title: "Conflict radar", icon: "merge", component: RadarView }],
    gitHints: (_ctx, target) => {
      if (target.view !== "graph") return [];
      const first = attention(store.get(target.repository))[0];
      if (!first || first.conflicts === 0) return [];
      return [
        {
          // A new state on either side is a new hint, even after the last one was dismissed.
          id: `collides-${first.reference}-${first.ours.slice(0, 12)}-${first.theirs.slice(0, 12)}`,
          text: `${summary(first)} A merge would stop there until you decide.`,
          actions: [
            { label: "Show files", run: show },
            { label: "Try the merge…", run: () => tryMerge(first) },
          ],
        },
      ];
    },
  };
}

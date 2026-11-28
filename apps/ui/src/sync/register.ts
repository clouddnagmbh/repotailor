// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand D: what the sync cluster puts into the window's regions (shell/regions.ts): the
// cluster in the `toolbar` (left, after the branch button), the keys Pull, Push and Fetch in
// `shortcut` and "Compare branches…" in `palette`. A key that has nothing to do right now lets
// the key through (`false`). The Pull key is `git pull`: on a diverged branch it pulls as Git does
// (merge, or rebase after `pull.rebase`/`branch.<name>.rebase`, decided by the core), with plan and
// Undo like the popover's "Pull (merge)"; the button keeps opening the picture (table 7.1).

import type { GitViews } from "@tailor-kit/git-ui";

import type { Regions } from "../shell/regions";
import type { AppState } from "../state/app.svelte";
import SyncCluster from "./SyncCluster.svelte";
import { stateOf } from "./model";
import { syncStoreFor } from "./store.svelte";

const done = new WeakSet<Regions>();

export function registerSync(app: AppState, views: GitViews): void {
  if (done.has(app.regions)) return;
  done.add(app.regions);
  const store = syncStoreFor(app, views);
  const state = () => (store.overview ? stateOf(store.overview, { remote: store.remote }) : "detached");
  const { regions } = app;

  regions.register("toolbar", {
    id: "sync",
    placement: "left",
    title: "Sync with the server",
    order: 20,
    when: (a) => a.activeTab !== null,
    component: SyncCluster,
  });

  regions.register("shortcut", {
    id: "fetch",
    run: () => {
      if (!store.overview) return false;
      void store.fetch();
    },
  });
  regions.register("shortcut", {
    id: "pull",
    run: () => {
      const s = state();
      if (s === "behind") void store.run("pull");
      else if (s === "diverged") void store.apply({ action: "pull" }, "resolve");
      else return false;
    },
  });
  regions.register("shortcut", {
    id: "push",
    run: () => {
      const s = state();
      if (s === "ahead") void store.run("push");
      else if (s === "unpublished") void store.run("publish");
      else if (s === "diverged") store.popover = "both";
      else return false;
    },
  });

  regions.register("palette", {
    id: "compare-branches",
    title: "Compare branches…",
    group: "Git",
    keywords: ["compare", "diff", "branches", "remote", "local", "ahead", "behind"],
    icon: "compare",
    run: () => store.openCompare(),
  });
}

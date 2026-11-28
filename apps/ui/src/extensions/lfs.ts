// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand E: Git LFS in the Git views, through the kit's extension points.
//
// - The Git panel (repository actions): "Git LFS" in the "More" menu opens the LFS view; while
//   LFS files of the repository are only pointers here, an inline action says how many
//   ("2 LFS files not downloaded").
// - The view "Git LFS" (`lfs/files`): files, missing objects, "Download", track and untrack.
// - Above the changes: a hint while files are only pointers, with "Download".
// - The status bar shows a running transfer (`lfs/LfsStatus.svelte`, same store).

import type { GitExtension } from "@tailor-kit/git-ui";

import { lfsStore, missing } from "../lfs/lfs-state.svelte";
import LfsView from "../lfs/LfsView.svelte";
import type { ExtensionDeps } from "./index";

export const LFS_VIEW = "lfs/files";

const notHere = (n: number) => (n === 1 ? "1 LFS file not downloaded" : `${n} LFS files not downloaded`);

export function lfsExtension({ app, views }: ExtensionDeps): GitExtension | null {
  const store = lfsStore(app);
  const show = () => views.open({ kind: "extension", id: LFS_VIEW, props: { app } });

  return {
    id: "lfs",
    gitActions: (_ctx, target) => {
      if (target.kind !== "repository") return [];
      const n = missing(store.get(target.repository));
      if (n > 0) return [{ id: "missing", label: notHere(n), icon: "warning", inline: true, run: show }];
      return [{ id: "lfs", label: "Git LFS", icon: "file", run: show }];
    },
    gitViews: () => [{ id: "files", title: "Git LFS", icon: "file", component: LfsView }],
    gitHints: (_ctx, target) => {
      if (target.view !== "changes") return [];
      const status = store.get(target.repository);
      const n = missing(status);
      if (n === 0) return [];
      return [
        {
          id: `lfs-missing-${n}`,
          text: `${notHere(n)}: ${n === 1 ? "it holds" : "they hold"} only a pointer until downloaded (offline or no access to the LFS server).`,
          actions: [
            { label: "Download", run: () => void store.download(target.repository, []) },
            { label: "Show files", run: show },
          ],
        },
      ];
    },
  };
}

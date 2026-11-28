// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand B: `staging`: the view where hunks and single lines of a file are put into the index
// ("Stage lines…" on a file). Since wave 8 (strand C) the commit needs no staging mode: the
// changes view takes whole files and single lines for the commit without touching the index, so
// the commit form no longer has a "Stage before committing" action or a staging list.

import type { GitExtension } from "@tailor-kit/git-ui";

import StagingView from "../staging/StagingView.svelte";
import { bindStaging, openStagingView } from "../staging/state.svelte";
import type { ExtensionDeps } from "./index";

export function stagingExtension(deps: ExtensionDeps): GitExtension | null {
  bindStaging(deps);
  return {
    id: "staging",
    gitViews: () => [{ id: "staging", title: "Stage lines", icon: "commit", component: StagingView }],
    gitActions: (_ctx, target) =>
      target.kind === "file" && target.rev === undefined
        ? [{ id: "choose-lines", label: "Stage lines…", icon: "commit", inline: true, run: () => openStagingView(target.path) }]
        : [],
  };
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Strand B: `staging`: the staging view that replaces the file list of the commit form. It is off
// by default ("commit without staging": the commit button commits the chosen files and never
// touches the index); the commit form's "Stage before committing" action turns it on for the
// session. The view where hunks and lines are chosen is also a Git view and an action on a file.

import type { GitExtension } from "@tailor-kit/git-ui";

import StagingList from "../staging/StagingList.svelte";
import StagingView from "../staging/StagingView.svelte";
import { bindStaging, openStagingView, stagingMode } from "../staging/state.svelte";
import type { ExtensionDeps } from "./index";

export function stagingExtension(deps: ExtensionDeps): GitExtension | null {
  bindStaging(deps);
  return {
    id: "staging",
    staging: { title: "Changes to stage", component: StagingList, active: () => stagingMode.enabled },
    gitViews: () => [{ id: "staging", title: "Stage lines", icon: "commit", component: StagingView }],
    gitActions: (_ctx, target) =>
      target.kind === "file" && target.rev === undefined
        ? [{ id: "choose-lines", label: "Stage lines…", icon: "commit", inline: true, run: () => openStagingView(target.path) }]
        : [],
    commitFormActions: () => [
      {
        id: "stage-first",
        label: stagingMode.enabled ? "Commit chosen files without staging" : "Stage before committing",
        icon: "commit",
        inline: true,
        run: () => {
          stagingMode.enabled = !stagingMode.enabled;
        },
      },
    ],
  };
}

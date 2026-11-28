// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 4, strand B: repository maintenance: branches to tidy up, large files, health, cleanup with undo.
// "Repository maintenance…" in the Git panel opens the view `maintenance/overview`.

import type { GitExtension } from "@tailor-kit/git-ui";

import { MaintenanceStore } from "../maintenance/state.svelte";
import MaintenanceView from "../maintenance/MaintenanceView.svelte";
import type { ExtensionDeps } from "./index";

export const MAINTENANCE_VIEW = "maintenance/overview";

export function maintenanceExtension({ app, views }: ExtensionDeps): GitExtension | null {
  const store = new MaintenanceStore(app, views);
  const show = () => views.open({ kind: "extension", id: MAINTENANCE_VIEW, props: { store } });
  return {
    id: "maintenance",
    gitViews: () => [{ id: "overview", title: "Repository maintenance", icon: "settings", component: MaintenanceView }],
    gitActions: (_ctx, target) =>
      target.kind === "repository" ? [{ id: "maintenance", label: "Repository maintenance…", icon: "settings", run: show }] : [],
  };
}

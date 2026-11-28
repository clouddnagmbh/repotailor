// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand C: what the main area shows when nothing else is open, registered in the `main`
// region (`shell/regions.ts`): the changes while the working tree has changes (or a merge is
// unfinished), else the history. The shell only renders the first entry whose condition holds.

import type { AppState } from "../state/app.svelte";
import { changesFor } from "./changes.svelte";
import ChangesWorkspace from "./ChangesWorkspace.svelte";
import HistoryMain from "./HistoryMain.svelte";

const done = new WeakSet<AppState>();

/** Whether the main area shows the changes: while they are being read (a clean tree flashes a
 *  skeleton, never the other way round), while there are files or a merge is not finished. */
export function showsChanges(app: AppState): boolean {
  const s = changesFor(app);
  return s.copy === null || s.files.length > 0 || s.merging || s.copy.operation !== undefined;
}

/** Registers the default views once per app. */
export function registerWorkspace(app: AppState): void {
  if (done.has(app)) return;
  done.add(app);
  changesFor(app);
  app.regions.register("main", { id: "changes", order: 10, when: showsChanges, component: ChangesWorkspace });
  app.regions.register("main", { id: "history", order: 20, when: () => true, component: HistoryMain });
}

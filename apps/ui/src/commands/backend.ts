// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// The one boundary between the UI and the core. Two implementations: Tauri (apps/desktop) and
// the mock (apps/ui/src/commands/mock, used by apps/dev and the unit tests). There is no web
// backend (decided 2026-11-25). Git, review and AI parts join from tailor-kit (strand K4), with
// the `GitHost` interface of packages/git-ui (seam N6).

import type { RepoSet } from "./types";

/** The repository tabs (wave 0, strand G2). Every call returns the whole set afterwards. */
export interface RepositoryTabsApi {
  list(): Promise<RepoSet>;
  /** Opens the working tree that contains `path` (the folder picker's answer) and activates it. */
  open(path: string): Promise<RepoSet>;
  activate(id: string): Promise<RepoSet>;
  close(id: string): Promise<RepoSet>;
  reorder(id: string, to: number): Promise<RepoSet>;
}

export interface Backend {
  /** "tauri" or "mock", for diagnostics only. */
  readonly kind: "tauri" | "mock";
  readonly tabs: RepositoryTabsApi;
}

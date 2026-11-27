// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// What the staging view shares between its parts. Nothing here is stored: the repository is the
// truth (product principle 1), and the one setting (stage first, or commit the chosen files as
// before) lives in memory for the session. The extension hands over the app when it is created;
// the views of the kit get no context (`GitHost.extensions.ctx` is `null`), so they read it here.

import type { GitApi } from "@tailor-kit/git-ui/api";

import type { ExtensionDeps } from "../extensions";

/** `false` (the default): the commit button commits the chosen files and never touches the index
 *  ("commit without staging"). `true`: the commit form shows the staging list and commits the
 *  index. */
export const stagingMode = $state({ enabled: false });

let deps: ExtensionDeps | null = null;

export function bindStaging(next: ExtensionDeps): void {
  deps = next;
  stagingMode.enabled = false;
}

export function stagingGit(): GitApi {
  if (!deps) throw new Error("the staging view is not bound to an app");
  return deps.app.backend.git;
}

export function openStagingView(path: string): void {
  deps?.views.open({ kind: "extension", id: "staging/staging", props: { path } });
}

export function reloadApp(): Promise<void> {
  return deps?.app.reload() ?? Promise.resolve();
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// What the staging view shares between its parts. Nothing here is stored: the repository is the
// truth (product principle 1). The extension hands over the app when it is created; the views of
// the kit get no context (`GitHost.extensions.ctx` is `null`), so they read it here.

import type { GitApi } from "@tailor-kit/git-ui/api";

import type { ExtensionDeps } from "../extensions";

let deps: ExtensionDeps | null = null;

export function bindStaging(next: ExtensionDeps): void {
  deps = next;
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

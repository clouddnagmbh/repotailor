// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// The Git extensions of wave 1, one per strand, handed to the kit's views through the extension
// point (`GitHost.extensions`). Each strand owns exactly its own file here; this list is the only
// shared line and the interface commit has already put every strand in it. An extension returns
// `null` until its strand lands.

import type { GitExtension, GitViews } from "@tailor-kit/git-ui";

import type { AppState } from "../state/app.svelte";
import { profilesExtension } from "./profiles";
import { reposExtension } from "./repos";
import { signingExtension } from "./signing";
import { sshExtension } from "./ssh";
import { stagingExtension } from "./staging";
import { syncExtension } from "./sync";

export interface ExtensionDeps {
  app: AppState;
  views: GitViews;
}

export function wave1Extensions(deps: ExtensionDeps): GitExtension[] {
  return [
    sshExtension(deps),
    stagingExtension(deps),
    reposExtension(deps),
    signingExtension(deps),
    profilesExtension(deps),
    syncExtension(deps),
  ].filter((e): e is GitExtension => e !== null);
}

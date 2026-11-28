// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 7, strand D: what links and "Open in RepoTailor" ask for (opens the folder as a tab, fills in the
// clone dialog). The extension adds no menu entry: it only starts listening for calls (once per app).

import type { GitExtension } from "@tailor-kit/git-ui";

import { openLinks } from "../open/links.svelte";
import type { ExtensionDeps } from "./index";

export function openExtension(deps: ExtensionDeps): GitExtension | null {
  openLinks(deps.app);
  return null;
}

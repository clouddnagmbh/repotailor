// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 3, strand A: Interactive rebase: the editor, the progress banner, drag and drop in the graph (cherry-pick,
// merge or rebase, reorder commits), pull with rebase.

import type { GitExtension } from "@tailor-kit/git-ui";

import type { ExtensionDeps } from "./index";

export function rebaseExtension(_deps: ExtensionDeps): GitExtension | null {
  return null;
}

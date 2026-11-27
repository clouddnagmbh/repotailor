// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 3, strand D: Submodules (state, init, update, add, remove, open as tab), sparse checkout, add and
// remove worktrees.

import type { GitExtension } from "@tailor-kit/git-ui";

import type { ExtensionDeps } from "./index";

export function submodulesExtension(_deps: ExtensionDeps): GitExtension | null {
  return null;
}

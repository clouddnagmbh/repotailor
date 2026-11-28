// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 8, strand B: the branch switcher (⌘B): the entry on branches in the sidebar and the graph that opens it.
// `null` until the strand lands.

import type { GitExtension } from "@tailor-kit/git-ui";

import type { ExtensionDeps } from "./index";

export function branchesExtension(_deps: ExtensionDeps): GitExtension | null {
  return null;
}

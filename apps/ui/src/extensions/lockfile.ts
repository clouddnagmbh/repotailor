// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 7, strand E: regenerate a conflicted lockfile (the action in the conflict view; shows the command first).

import type { GitExtension } from "@tailor-kit/git-ui";

import type { ExtensionDeps } from "./index";

export function lockfileExtension(_deps: ExtensionDeps): GitExtension | null {
  return null;
}

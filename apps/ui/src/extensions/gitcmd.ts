// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 4, strand A: paste a Git command: palette entry, explanation, plan or dry run, run, the command in every plan.

import type { GitExtension } from "@tailor-kit/git-ui";

import type { ExtensionDeps } from "./index";

export function gitCommandExtension(_deps: ExtensionDeps): GitExtension | null {
  return null;
}

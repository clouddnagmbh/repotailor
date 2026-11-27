// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 2, strand C: "Try first…" on every rewriting action, the dry-run view with result graph and diff.

import type { GitExtension } from "@tailor-kit/git-ui";

import type { ExtensionDeps } from "./index";

export function dryRunExtension(_deps: ExtensionDeps): GitExtension | null {
  return null;
}

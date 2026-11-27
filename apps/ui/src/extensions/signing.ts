// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Strand D: Signature badges in the graph and the commit details, `commitFormActions` to sign.

import type { GitExtension } from "@tailor-kit/git-ui";

import type { ExtensionDeps } from "./index";

export function signingExtension(_deps: ExtensionDeps): GitExtension | null {
  return null;
}

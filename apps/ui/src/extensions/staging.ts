// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Strand B: `staging`: the staging view that replaces the file list of the commit form.

import type { GitExtension } from "@tailor-kit/git-ui";

import type { ExtensionDeps } from "./index";

export function stagingExtension(_deps: ExtensionDeps): GitExtension | null {
  return null;
}

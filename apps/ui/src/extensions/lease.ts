// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 3, strand B: "Force push with lease…" after a refused push of a rewritten branch, with its plan.

import type { GitExtension } from "@tailor-kit/git-ui";

import type { ExtensionDeps } from "./index";

export function leaseExtension(_deps: ExtensionDeps): GitExtension | null {
  return null;
}

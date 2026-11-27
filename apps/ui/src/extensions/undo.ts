// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 2, strand B: ⌘/Ctrl+Z and ⇧⌘Z/Ctrl+Shift+Z on Git operations (not inside text fields), the "Undo" hint after each operation.

import type { GitExtension } from "@tailor-kit/git-ui";

import type { ExtensionDeps } from "./index";

export function undoExtension(_deps: ExtensionDeps): GitExtension | null {
  return null;
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 7, strand A: the built-in terminal (the bottom area, Ctrl+` and the entry in the status bar once it is switched on in the settings).

import type { GitExtension } from "@tailor-kit/git-ui";

import type { ExtensionDeps } from "./index";

export function terminalExtension(_deps: ExtensionDeps): GitExtension | null {
  return null;
}

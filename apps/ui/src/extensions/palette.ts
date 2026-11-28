// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 8, strand B: the command palette (⌘K): the commands that are not Git actions of an extension; every Git action of every extension is in the palette without this file.
// `null` until the strand lands.

import type { GitExtension } from "@tailor-kit/git-ui";

import type { ExtensionDeps } from "./index";

export function paletteExtension(_deps: ExtensionDeps): GitExtension | null {
  return null;
}

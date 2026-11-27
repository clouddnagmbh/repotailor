// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Strand A: Host-key prompt while a remote action runs (polls `backend.ssh.pendingHostKeys`).

import type { GitExtension } from "@tailor-kit/git-ui";

import type { ExtensionDeps } from "./index";

export function sshExtension(_deps: ExtensionDeps): GitExtension | null {
  return null;
}

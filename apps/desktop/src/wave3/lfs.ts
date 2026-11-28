// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand E: `LfsApi` on the Tauri commands of apps/desktop/src-tauri/src/lfs.rs.

import type { LfsApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function lfsApi(call: Call): LfsApi {
  return {
    status: () => call("lfs_status"),
    pull: (paths) => call("lfs_pull", { paths }),
    track: (pattern) => call("lfs_track", { pattern }),
    untrack: (pattern) => call("lfs_untrack", { pattern }),
    progress: () => call("lfs_progress"),
  };
}

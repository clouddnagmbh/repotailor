// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand C: `DryRunApi` on the Tauri commands `dryrun_*` (crates/rpt-app/src/dryrun.rs).

import type { DryRunApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function dryRunApi(call: Call): DryRunApi {
  return {
    run: (action) => call("dryrun_run", { action }),
    fileDiff: (id, path) => call("dryrun_file_diff", { id, path }),
    accept: (id) => call("dryrun_accept", { id }),
    discard: (id) => call("dryrun_discard", { id }),
  };
}

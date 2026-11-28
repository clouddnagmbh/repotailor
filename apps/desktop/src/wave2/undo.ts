// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand B: `UndoApi` on the Tauri commands `undo_*` (crates/rpt-app/src/undo.rs).

import type { UndoApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function undoApi(call: Call): UndoApi {
  return {
    state: () => call("undo_state"),
    undo: (id) => call("undo_undo", { id }),
    redo: (id) => call("undo_redo", { id }),
  };
}

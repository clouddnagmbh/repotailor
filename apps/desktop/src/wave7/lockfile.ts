// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 7, strand E: `LockfileApi` on the Tauri commands of apps/desktop/src-tauri/src/lockfile.rs.

import { listen } from "@tauri-apps/api/event";
import type { LockfileApi } from "@repotailor/ui/backend";
import type { LockfileOutput } from "@repotailor/ui/types";

import type { Call } from "../backend";

export function lockfileApi(call: Call): LockfileApi {
  return {
    conflicted: () => call("lockfile_conflicted"),
    plan: (path) => call("lockfile_plan", { path }),
    regenerate: (plan) => call("lockfile_regenerate", { plan }),
    onOutput: (handler) => {
      let stop: (() => void) | null = null;
      let stopped = false;
      void listen<LockfileOutput>("lockfile://output", (e) => handler(e.payload)).then((off) => {
        if (stopped) off();
        else stop = off;
      });
      return () => {
        stopped = true;
        stop?.();
      };
    },
  };
}

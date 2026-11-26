// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// The Backend on Tauri commands. Every command is registered three times on the Rust side
// (src-tauri/build.rs, `generate_handler!` in src-tauri/src/lib.rs, capabilities/default.json);
// backend.test.ts checks that those three and COMMANDS below are the same list.

import { BackendError, type Backend, type RepositoryTabsApi } from "@gittailor/ui/backend";
import type { RepoSet } from "@gittailor/ui/types";

export const COMMANDS = ["tabs_list", "tabs_pick", "tabs_open", "tabs_activate", "tabs_close", "tabs_reorder"] as const;

export type Command = (typeof COMMANDS)[number];
export type Invoke = (cmd: Command, args?: Record<string, unknown>) => Promise<unknown>;

export class TauriBackend implements Backend {
  readonly kind = "tauri" as const;
  readonly tabs: RepositoryTabsApi;

  constructor(invoke: Invoke) {
    const call = async (cmd: Command, args?: Record<string, unknown>): Promise<RepoSet> => {
      try {
        return (await invoke(cmd, args)) as RepoSet;
      } catch (e) {
        throw BackendError.from(e);
      }
    };
    this.tabs = {
      list: () => call("tabs_list"),
      pick: () => call("tabs_pick"),
      open: (path) => call("tabs_open", { path }),
      activate: (id) => call("tabs_activate", { id }),
      close: (id) => call("tabs_close", { id }),
      reorder: (id, to) => call("tabs_reorder", { id, to }),
    };
  }
}

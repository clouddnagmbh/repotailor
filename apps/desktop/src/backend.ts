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

/** The Git core is not connected yet (gate point G-11, after `tk-git`). Every call rejects with
 *  a clear message; the real app never shows made-up data. The optional methods stay absent so
 *  the views do not offer what is not there. */
function unavailable<T extends object>(part: string, optional: readonly string[] = []): T {
  return new Proxy({} as T, {
    get(_target, name) {
      // Not a promise, not an optional method, not a symbol probe.
      if (typeof name !== "string" || name === "then" || optional.includes(name)) return undefined;
      return () => Promise.reject(new BackendError("shell", `Git is not connected yet (${part}.${name}): the Git core arrives with gate point G-11.`));
    },
  });
}

export class TauriBackend implements Backend {
  readonly kind = "tauri" as const;
  readonly tabs: RepositoryTabsApi;
  readonly git = unavailable<Backend["git"]>("git", ["pickRepository"]);
  readonly repositories = unavailable<Backend["repositories"]>("repositories", ["openPath"]);
  readonly review = unavailable<Backend["review"]>("review");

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

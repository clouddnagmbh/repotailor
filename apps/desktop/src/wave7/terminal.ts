// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 7, strand A: `TerminalApi` on the Tauri commands of apps/desktop/src-tauri/src/terminal.rs.

import { listen } from "@tauri-apps/api/event";
import type { TerminalApi } from "@repotailor/ui/backend";
import type { TerminalEvent } from "@repotailor/ui/types";

import type { Call } from "../backend";

export function terminalApi(call: Call): TerminalApi {
  return {
    settings: () => call("terminal_settings"),
    setSettings: (settings) => call("terminal_set_settings", { settings }),
    spawn: (size, shell) => call("terminal_spawn", { shell: shell ?? null, size }),
    list: (worktree) => call("terminal_list", { worktree: worktree ?? null }),
    write: (session, data) => call("terminal_write", { session, data }),
    resize: (session, size) => call("terminal_resize", { session, size }),
    close: (session) => call("terminal_close", { session }),
    onEvent: (handler) => {
      let stop: (() => void) | null = null;
      let stopped = false;
      void listen<TerminalEvent>("terminal://event", (e) => handler(e.payload)).then((off) => {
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

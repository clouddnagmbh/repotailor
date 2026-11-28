// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 7, strand D: `OpenApi` on the Tauri commands of apps/desktop/src-tauri/src/open.rs.

import { listen } from "@tauri-apps/api/event";
import type { OpenApi } from "@repotailor/ui/backend";
import type { DeepLink } from "@repotailor/ui/types";

import type { Call } from "../backend";

export function openApi(call: Call): OpenApi {
  return {
    parseLink: (link) => call("open_parse_link", { link }),
    takePending: () => call("open_take_pending"),
    onLink: (handler) => {
      let stop: (() => void) | null = null;
      let stopped = false;
      void listen<DeepLink>("open://link", (e) => handler(e.payload)).then((off) => {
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

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand G: `PluginsApi` on the Tauri commands of apps/desktop/src-tauri/src/plugins.rs.

import type { PluginsApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function pluginsApi(call: Call): PluginsApi {
  return {
    list: () => call("plugins_list"),
    setEnabled: (id, enabled) => call("plugins_set_enabled", { id, enabled }),
    install: (path) => call("plugins_install", { path: path ?? null }),
    remove: (id) => call("plugins_remove", { id }),
    differs: (path) => call("structure_differs", { path }),
    diff: (request) => call("structure_diff", { request }),
  };
}

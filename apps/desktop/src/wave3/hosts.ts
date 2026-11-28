// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand H: `HostsApi` on the Tauri commands of apps/desktop/src-tauri/src/hosts.rs.

import type { HostsApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function hostsApi(call: Call): HostsApi {
  return {
    list: () => call("hosts_list"),
    save: (host) => call("hosts_save", { host }),
    remove: (host) => call("hosts_remove", { host }),
    detect: () => call("hosts_detect"),
  };
}

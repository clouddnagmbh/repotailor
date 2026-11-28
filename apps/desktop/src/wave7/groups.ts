// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 7, strand B: `GroupsApi` on the Tauri commands of apps/desktop/src-tauri/src/groups.rs.

import type { GroupsApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function groupsApi(call: Call): GroupsApi {
  return {
    list: () => call("tabs_groups_list"),
    create: (name, repos) => call("tabs_groups_create", { name, repos }),
    rename: (id, name) => call("tabs_groups_rename", { id, name }),
    assign: (repo, group, to) => call("tabs_groups_assign", { repo, group: group ?? null, to: to ?? null }),
    collapse: (id, collapsed) => call("tabs_groups_collapse", { id, collapsed }),
    remove: (id) => call("tabs_groups_remove", { id }),
    open: (id) => call("tabs_groups_open", { id }),
    close: (id) => call("tabs_groups_close", { id }),
  };
}

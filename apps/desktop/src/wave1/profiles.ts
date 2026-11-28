// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand E: `ProfilesApi` on the Tauri commands `profiles_*` (crates/rpt-app/src/profiles.rs).

import type { ProfilesApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function profilesApi(call: Call): ProfilesApi {
  return {
    list: () => call("profiles_list"),
    save: (profile) => call("profiles_save", { profile }),
    delete: (id) => call("profiles_delete", { id }),
    setDefault: (id) => call("profiles_set_default", { id }),
    assign: (id, once) => call("profiles_assign", { id, once: once ?? false }),
    resolve: () => call("profiles_resolve"),
  };
}

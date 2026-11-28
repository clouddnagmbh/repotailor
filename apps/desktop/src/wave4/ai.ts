// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 4, strand E: `AiApi` on the Tauri commands of apps/desktop/src-tauri/src/ai.rs. Events of
// a running task come as the Tauri event `ai://event` (`AiTaskEvent`); `run` passes on those of
// its own id.

import { listen } from "@tauri-apps/api/event";
import type { AiApi } from "@repotailor/ui/backend";
import type { AiTaskEvent } from "@repotailor/ui/types";

import type { Call } from "../backend";

export function aiApi(call: Call): AiApi {
  return {
    settings: () => call("ai_settings"),
    setSettings: (settings) => call("ai_set_settings", { settings }),
    hasKey: (provider) => call("ai_has_key", { provider }),
    deleteKey: (provider) => call("ai_delete_key", { provider }),
    hasProfileKey: (profile) => call("ai_has_profile_key", { profile }),
    setProfileKey: (profile, key) => call("ai_set_profile_key", { profile, key }),
    deleteProfileKey: (profile) => call("ai_delete_profile_key", { profile }),
    policy: () => call("ai_policy"),
    setDeviceOptOut: (off) => call("ai_set_device_opt_out", { off }),
    preview: (task) => call("ai_preview", { task }),
    confirmPreview: (profile) => call("ai_confirm_preview", { profile }),
    run: async (id, task, onEvent) => {
      if (!onEvent) return call("ai_run", { id, task });
      const off = await listen<AiTaskEvent>("ai://event", (e) => {
        if (e.payload.id === id) onEvent(e.payload);
      });
      try {
        return await call("ai_run", { id, task });
      } finally {
        off();
      }
    },
    cancel: (id) => call("ai_cancel", { id }),
  };
}

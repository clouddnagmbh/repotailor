// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Strand F: `SecretProtectionApi` on the Tauri commands `secrets_*` (crates/gt-app/src/rescue.rs).

import type { SecretProtectionApi } from "@gittailor/ui/backend";

import type { Call } from "../backend";

export function secretsApi(call: Call): SecretProtectionApi {
  return {
    scanOutgoing: () => call("secrets_scan_outgoing"),
    scanHistory: () => call("secrets_scan_history"),
    rescuePlan: (request) => call("secrets_rescue_plan", { request }),
    rescue: (request) => call("secrets_rescue", { request }),
  };
}

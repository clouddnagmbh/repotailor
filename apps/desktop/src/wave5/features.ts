// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 5: `FeaturesApi` on the Tauri command of apps/desktop/src-tauri/src/features.rs.

import type { FeaturesApi } from "@gittailor/ui/backend";

import type { Call } from "../backend";

export function featuresApi(call: Call): FeaturesApi {
  return { enabled: (feature) => call("features_enabled", { feature }) };
}

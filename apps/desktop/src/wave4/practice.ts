// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 4, strand C: `PracticeApi` on the Tauri commands of apps/desktop/src-tauri/src/practice.rs.

import type { PracticeApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function practiceApi(call: Call): PracticeApi {
  return {
    lessons: () => call("practice_lessons"),
    start: (lesson) => call("practice_start", { lesson }),
    progress: () => call("practice_progress"),
    reset: () => call("practice_reset"),
    remove: (id) => call("practice_remove", { id }),
  };
}

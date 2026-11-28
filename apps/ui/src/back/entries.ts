// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 8: the quick switcher's entry "Back to <branch>" (⌘/Ctrl+P), while there is one.

import type { AppState } from "../state/app.svelte";
import { backController } from "./back-state.svelte";

export function backEntries(app: AppState): { id: string; label: string; detail: string; run: () => unknown }[] {
  const back = backController(app);
  const label = back.label;
  return label ? [{ id: "cmd:back", label, detail: "Switch to the previous branch", run: back.switchBack }] : [];
}

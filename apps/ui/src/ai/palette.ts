// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The sparkle of the context bar opens the command palette on the AI actions of the selection.

import type { AppState } from "../state/app.svelte";
import { PALETTE_EVENT } from "./controller.svelte";

/** Asks the palette for the AI actions of the selection. A palette that handles `PALETTE_EVENT`
 *  claims it with `preventDefault()` and reads `detail.group`; otherwise the plain palette opens. */
export function openAiPalette(app: AppState): void {
  const claimed = !window.dispatchEvent(new CustomEvent(PALETTE_EVENT, { cancelable: true, detail: { group: "ai" } }));
  if (claimed) return;
  app.regions.entries("shortcut", app).find((s) => s.id === "palette")?.run(app);
}

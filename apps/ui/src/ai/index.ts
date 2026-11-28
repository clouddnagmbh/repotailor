// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// What other parts of the window need from AI at the place of the task: the first-run question
// ("Use AI?", strand A) calls `setupAi`, the inspector (strand A) shows `ExplainPanel` and claims
// `REVEAL_EVENT`, the palette (strand B) claims `PALETTE_EVENT`.

export { AiInline, PALETTE_EVENT, REVEAL_EVENT, aiInline, type ConsentRequest, type ExplainState, type SuggestTarget } from "./controller.svelte";
export { default as ExplainPanel } from "./ExplainPanel.svelte";

import type { AppState } from "../state/app.svelte";
import { aiInline } from "./controller.svelte";

/** Opens the setup ("AI: Set up with your own key…"): the kit's settings dialog. */
export function setupAi(app: AppState): void {
  aiInline(app).setup();
}

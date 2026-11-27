// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// What the time machine's parts share: the app (bound when the extension is created; the kit's
// views get no context) and the interrupted operation of the active repository, if any. Nothing
// is stored here: the timeline lives in the repository (`refs/gittailor/…`, product principle 1).

import type { ExtensionDeps } from "../extensions";
import type { Recovery } from "../commands/types";

export const recoveryState = $state<{ repository: string | null; recovery: Recovery | null }>({
  repository: null,
  recovery: null,
});

let deps: ExtensionDeps | null = null;

export function bindTimeMachine(next: ExtensionDeps): void {
  deps = next;
  recoveryState.repository = null;
  recoveryState.recovery = null;
}

export function boundDeps(): ExtensionDeps {
  if (!deps) throw new Error("the time machine is not bound to an app");
  return deps;
}

export function openTimeline(): void {
  deps?.views.open({ kind: "extension", id: "timemachine/timeline", props: {} });
}

/** Asks the backend once per repository whether an operation was interrupted there. */
export async function checkRecovery(repository: string): Promise<void> {
  if (!deps || recoveryState.repository === repository) return;
  recoveryState.repository = repository;
  recoveryState.recovery = null;
  try {
    const r = await deps.app.backend.timeMachine.recovery();
    if (recoveryState.repository === repository) recoveryState.recovery = r;
  } catch {
    // No answer, no hint: the timeline shows the error when opened.
  }
}

/** Answers the recovery and reloads what the views show. */
export async function resolveRecovery(choice: "back" | "keep"): Promise<string> {
  const d = boundDeps();
  const result = await d.app.backend.timeMachine.resolveRecovery(choice);
  recoveryState.recovery = null;
  await d.app.reload();
  return result?.message ?? "Nothing to recover.";
}

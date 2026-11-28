// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// What the time machine's parts share: the app (bound when the extension is created; the kit's
// views get no context) and the interrupted operation of the active repository, if any. It is
// asked for whenever the active tab changes or the views reload; when one is found and no view
// is open, the timeline opens with the question "back or keep". Nothing is stored here: the
// timeline lives in the repository (`refs/repotailor/…`, product principle 1).

import type { ExtensionDeps } from "../extensions";
import type { Recovery, RecoveryChoice } from "../commands/types";

export const TIMELINE_VIEW = "timemachine/timeline";

export const recoveryState = $state<{ repository: string | null; recovery: Recovery | null }>({
  repository: null,
  recovery: null,
});

let deps: ExtensionDeps | null = null;
let stop: (() => void) | null = null;
let seq = 0;

export function bindTimeMachine(next: ExtensionDeps): void {
  stop?.();
  deps = next;
  recoveryState.repository = null;
  recoveryState.recovery = null;
  stop = $effect.root(() => {
    $effect(() => {
      const id = next.app.activeTab?.id ?? null;
      void next.app.reloadCount;
      if (id) queueMicrotask(() => void check(next, id));
    });
  });
}

export function boundDeps(): ExtensionDeps {
  if (!deps) throw new Error("the time machine is not bound to an app");
  return deps;
}

export function openTimeline(): void {
  deps?.views.open({ kind: "extension", id: TIMELINE_VIEW, props: {} });
}

async function check(d: ExtensionDeps, repository: string): Promise<void> {
  const mine = ++seq;
  let found: Recovery | null = null;
  try {
    found = await d.app.backend.timeMachine.recovery();
  } catch {
    // No answer, no hint: the timeline shows the error when opened.
  }
  if (mine !== seq || d.app.activeTab?.id !== repository) return;
  const fresh = found !== null && recoveryState.recovery?.id !== found.id;
  recoveryState.repository = repository;
  recoveryState.recovery = found;
  if (fresh && d.views.current === null) openTimeline();
}

/** The interrupted operation of `repository`, if one was found. */
export function recoveryOf(repository: string): Recovery | null {
  return recoveryState.repository === repository ? recoveryState.recovery : null;
}

/** Answers the recovery and reloads what the views show. */
export async function resolveRecovery(choice: RecoveryChoice): Promise<string> {
  const d = boundDeps();
  const result = await d.app.backend.timeMachine.resolveRecovery(choice);
  recoveryState.recovery = null;
  await d.app.reload();
  return result?.message ?? "Nothing to recover.";
}

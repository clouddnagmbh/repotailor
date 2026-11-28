// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand B: whether the current branch was rewritten after it was pushed (it and its
// upstream went apart, and what the server has was in the branch once: `--force-if-includes`),
// so a normal push is refused and "Force push with lease…" is the way. Read again with the
// active tab and after every reload.

import type { ForcePushPlan } from "../commands/types";
import type { AppState } from "../state/app.svelte";

export class LeaseState {
  /** The plan of a force push of the current branch when it was rewritten; else `null`. */
  rewritten = $state<ForcePushPlan | null>(null);
  #app: AppState;
  #cleanup: () => void;
  #token = 0;

  constructor(app: AppState) {
    this.#app = app;
    this.#cleanup = $effect.root(() => {
      $effect(() => {
        void app.activeTab?.id;
        void app.reloadCount;
        void this.refresh();
      });
    });
  }

  dispose(): void {
    this.#cleanup();
  }

  async refresh(): Promise<void> {
    const token = ++this.#token;
    const { backend, activeTab } = this.#app;
    let found: ForcePushPlan | null = null;
    if (activeTab) {
      try {
        const s = await backend.git.status();
        if (s.branch && s.upstream && s.ahead > 0 && s.behind > 0) {
          const plan = await backend.lease.plan({ expect: "" });
          if (plan.integrated && plan.overwritten.length > 0) found = plan;
        }
      } catch {
        found = null;
      }
    }
    if (token === this.#token) this.rewritten = found;
  }
}

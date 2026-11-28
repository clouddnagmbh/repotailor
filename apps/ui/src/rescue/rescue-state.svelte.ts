// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 2, strand F: what the push hint needs to know, the secrets in the commits that a push would
// send, as the core last said it. Read again with the active tab and after every reload.

import type { CommitFinding } from "../commands/types";
import type { AppState } from "../state/app.svelte";

export class RescueState {
  findings = $state<CommitFinding[]>([]);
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
    const found = activeTab ? await backend.secrets.scanOutgoing().then((s) => s.findings, () => []) : [];
    if (token === this.#token) this.findings = found;
  }
}

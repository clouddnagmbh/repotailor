// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// App state of the shell: the repository tabs, as the backend last answered them. Every action
// goes through the backend and takes its whole answer; the UI never edits the set itself, so it
// cannot drift from what the core stored.

import { BackendError, type Backend } from "../commands/backend";
import type { RepoSet, RepoTab } from "../commands/types";

export class AppState {
  set = $state<RepoSet>({ tabs: [], active: null });
  /** The first answer has arrived. */
  ready = $state(false);
  /** Message of the last failed action, cleared by the next successful one. */
  error = $state<string | null>(null);
  readonly activeTab: RepoTab | null = $derived(this.set.tabs.find((t) => t.id === this.set.active) ?? null);

  constructor(readonly backend: Backend) {}

  async init(): Promise<void> {
    await this.#run(() => this.backend.tabs.list());
    this.ready = true;
  }

  pick = () => this.#run(() => this.backend.tabs.pick());
  open = (path: string) => this.#run(() => this.backend.tabs.open(path));
  activate = (id: string) => this.#run(() => this.backend.tabs.activate(id));
  close = (id: string) => this.#run(() => this.backend.tabs.close(id));
  reorder = (id: string, to: number) => this.#run(() => this.backend.tabs.reorder(id, to));

  /** Activates the tab `offset` places away from the active one, wrapping around. */
  cycle = (offset: number) => {
    const tabs = this.set.tabs;
    if (tabs.length < 2) return Promise.resolve();
    const i = tabs.findIndex((t) => t.id === this.set.active);
    const next = tabs[(((i + offset) % tabs.length) + tabs.length) % tabs.length]!;
    return this.activate(next.id);
  };

  async #run(call: () => Promise<RepoSet>): Promise<void> {
    try {
      this.set = await call();
      this.error = null;
    } catch (e) {
      this.error = BackendError.from(e).message;
    }
  }
}

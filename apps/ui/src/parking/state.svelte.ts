// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The parked changes of the active repository for the extension's hint and view (wave 2, strand
// E): read once per `AppState.reloadCount` and per own change, cached, never inside a derivation
// (reads are synchronous, the request happens in a microtask).

import type { ParkedChanges } from "../commands/types";
import type { AppState } from "../state/app.svelte";

export class ParkingStore {
  #lists = $state<Record<string, ParkedChanges[]>>({});
  #asked = new Set<string>();
  /** Counts own changes (bring back, drop), so the next read asks again. */
  #epoch = $state(0);
  /** Failure of the last request, plain words. */
  error = $state<string | null>(null);

  constructor(readonly app: AppState) {}

  #key(repo: string): string {
    return `${this.app.reloadCount}\n${this.#epoch}\n${repo}`;
  }

  /** The parked changes of `repo` (the active one only); `null` while they are read. */
  list(repo: string): ParkedChanges[] | null {
    const key = this.#key(repo);
    const known = this.#lists[key];
    if (known || repo !== this.app.activeTab?.id) return known ?? null;
    if (!this.#asked.has(key)) {
      this.#asked.add(key);
      queueMicrotask(() => void this.#load(key));
    }
    return null;
  }

  async #load(key: string): Promise<void> {
    try {
      const list = await this.app.backend.parking.list();
      this.#lists = { ...this.#lists, [key]: list };
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
      this.#lists = { ...this.#lists, [key]: [] };
    }
  }

  /** Brings the changes parked for `branch` back; the Git views read again. */
  async unpark(branch: string): Promise<string> {
    const done = await this.app.backend.parking.unpark(branch);
    this.#epoch++;
    await this.app.reload();
    return done.message;
  }

  /** Drops them (a snapshot keeps them). */
  async drop(branch: string): Promise<void> {
    await this.app.backend.parking.drop(branch);
    this.#epoch++;
  }
}

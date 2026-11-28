// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The statistics view's state (wave 8, strand E; V10): the numbers of the active repository, for
// the whole history or one path. Reads only, and a run that is still going is cancelled when the
// view closes or the filter changes (`StatsApi.cancel`).

import type { AppState } from "../state/app.svelte";
import { BackendError } from "../commands/backend";
import type { ActivityStats, AuthorStats, StatsQuery } from "../commands/types";
import { normalizePath } from "./model";

export class StatsStore {
  activity = $state<ActivityStats | null>(null);
  authors = $state<AuthorStats | null>(null);
  loading = $state(false);
  error = $state<string | null>(null);
  /** The path the numbers are of (`undefined`: everything). */
  path = $state<string | undefined>(undefined);
  #run = 0;

  constructor(readonly app: AppState) {}

  async load(text?: string): Promise<void> {
    if (text !== undefined) this.path = normalizePath(text);
    const run = ++this.#run;
    this.loading = true;
    this.error = null;
    const stats = this.app.backend.stats;
    const query: StatsQuery = this.path ? { path: this.path } : {};
    try {
      await stats.cancel();
      const [activity, authors] = await Promise.all([stats.activity(query), stats.authors(query)]);
      if (run !== this.#run) return;
      this.activity = activity;
      this.authors = authors;
    } catch (e) {
      if (run !== this.#run) return;
      this.error = BackendError.from(e).message;
    } finally {
      if (run === this.#run) this.loading = false;
    }
  }

  /** Stops what is still being worked out (the view closed). */
  close(): void {
    this.#run++;
    this.loading = false;
    void this.app.backend.stats.cancel().catch(() => {});
  }
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// What the graphics need from the repository besides what the views already read (wave 8, strand
// E): the file activity of the last 90 days for the file tree. One read of the churn per repository
// and reload, started by the first question of the tree, never by a getter's side effect on the
// repository: it only reads.

import type { FileActivity } from "@tailor-kit/git-ui";

import type { AppState } from "../state/app.svelte";
import { ACTIVITY_DAYS, activityIndex } from "./activity";

export class VizState {
  #index = $state<Map<string, FileActivity>>(new Map());
  #key = "";

  constructor(private readonly app: AppState) {}

  /** The activity of a path of the active repository; `null` while unknown or nothing changed. */
  fileActivity(path: string): FileActivity | null {
    const repo = this.app.activeTab?.id;
    if (!repo) return null;
    const key = `${repo}\n${this.app.reloadCount}`;
    if (key !== this.#key) {
      this.#key = key;
      queueMicrotask(() => void this.#load(repo, key));
    }
    return this.#index.get(path.startsWith("/") ? path : `/${path}`) ?? null;
  }

  async #load(repo: string, key: string): Promise<void> {
    try {
      const since = Math.floor(Date.now() / 1000) - ACTIVITY_DAYS * 86_400;
      const churn = await this.app.backend.stats.churn({ since });
      if (this.#key === key && this.app.activeTab?.id === repo) this.#index = activityIndex(churn.files);
    } catch {
      // The tree shows no bars when the numbers cannot be read; nothing else depends on them.
      if (this.#key === key) this.#index = new Map();
    }
  }
}

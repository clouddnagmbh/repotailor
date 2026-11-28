// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand F: what the commit form helpers and the pull request offer need to know about the active
// repository, as the backend last said it: the commit template, the Git host of `origin`, the
// current branch and its upstream. Refreshed with the active tab and every reload.

import type { GitStatus, ReviewRepo } from "@tailor-kit/git-ui";

import type { AppState } from "../state/app.svelte";
import { TEMPLATE_TEXT_KEY, templateMessage } from "./sync-text";

/** Branches a pull request is not made from (the targets). */
export const DEFAULT_BRANCHES: ReadonlySet<string> = new Set(["main", "master", "develop", "trunk"]);

export class SyncState {
  /** The commit template as a message starts; `null`: none configured. */
  template = $state<string | null>(null);
  review = $state<ReviewRepo | null>(null);
  status = $state<GitStatus | null>(null);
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

  /** A pull request can be made from the current branch: it is on the remote, `origin` is on
   *  GitHub or GitLab, and it is not a default branch. */
  get pullBranch(): string | null {
    const s = this.status;
    if (!this.review || !s?.branch || !s.upstream || DEFAULT_BRANCHES.has(s.branch)) return null;
    return s.branch;
  }

  async refresh(): Promise<void> {
    const token = ++this.#token;
    const { backend, activeTab } = this.#app;
    if (!activeTab) {
      this.template = null;
      this.review = null;
      this.status = null;
      return;
    }
    const [template, review, status] = await Promise.all([
      backend.git.config(TEMPLATE_TEXT_KEY).catch(() => null),
      backend.review.repo().catch(() => null),
      backend.git.status().catch(() => null),
    ]);
    if (token !== this.#token) return;
    const text = template === null ? "" : templateMessage(template);
    this.template = text === "" ? null : text;
    this.review = review;
    this.status = status;
  }
}

const states = new WeakMap<AppState, SyncState>();

/** The one `SyncState` of an app, shared by the commit form part (`sync.ts`) and the sync actions
 *  (`sync-actions.ts`) so the repository is read once per change. */
export function syncStateFor(app: AppState): SyncState {
  let state = states.get(app);
  if (!state) states.set(app, (state = new SyncState(app)));
  return state;
}

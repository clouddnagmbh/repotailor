// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The input of the branch map (wave 8, strand E; V1): the graph of the repository, its local
// branches and the stacks, read again after every reload. Reads only.

import type { BranchMapInput } from "@tailor-kit/git-ui";

import { BackendError } from "../commands/backend";
import type { AppState } from "../state/app.svelte";

/** The most commits the map reads: the map spreads only the stations of the branches, so this is a
 *  bound on reading, not on what is drawn. */
export const MAP_COMMITS = 20_000;

export class BranchMapStore {
  input = $state<BranchMapInput | null>(null);
  error = $state<string | null>(null);
  #key = "";

  constructor(readonly app: AppState) {}

  /** Reads the map of the active repository once per reload; call it from an effect. */
  ensure(): void {
    const repo = this.app.activeTab?.id;
    if (!repo) {
      this.input = null;
      return;
    }
    const key = `${repo}\n${this.app.reloadCount}`;
    if (key === this.#key) return;
    this.#key = key;
    void this.#load(repo, key);
  }

  async #load(repo: string, key: string): Promise<void> {
    try {
      const git = this.app.backend.git;
      const [page, stacks] = await Promise.all([
        git.graph({ limit: MAP_COMMITS }),
        this.app.backend.stacks.list().catch(() => ({ stacks: [] })),
      ]);
      if (this.#key !== key) return;
      const stacked: Record<string, string> = {};
      for (const s of stacks.stacks) for (const b of s.branches) stacked[b.name] = b.parent ?? s.trunk;
      this.input = {
        commits: page.commits.map((c) => ({ oid: c.oid, parents: c.parents, time: c.time })),
        refs: page.refs
          .filter((r) => r.kind === "local")
          .map((r) => ({
            name: r.name,
            target: r.target,
            current: r.current,
            ahead: r.ahead,
            behind: r.behind,
            ...(r.upstream ? { upstream: r.upstream } : {}),
          })),
        now: Math.floor(Date.now() / 1000),
        stacked,
      };
      this.error = null;
    } catch (e) {
      if (this.#key === key) this.error = BackendError.from(e).message;
    }
  }
}

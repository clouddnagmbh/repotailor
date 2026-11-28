// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The conflict radar's result for the views (wave 2, strand D): asked from `ConflictRadarApi.get`
// for the active repository, again after every reload of the views (`AppState.reloadCount`) and
// every few seconds while a tab is open (the core recomputes in the background; `get` answers
// from memory). Reads are cheap and synchronous, so the kit's extension points (called inside
// `$derived`) can use them; requests and writes happen in a microtask, never inside a
// derivation.

import type { GitAction } from "@tailor-kit/git-ui/types";

import type { ConflictForecast, ConflictRadar, ForecastTarget } from "../commands/types";
import type { AppState } from "../state/app.svelte";

/** How often the open radar asks the core for its latest result. */
export const POLL_MS = 5000;

/** The other side in a few words: "main", "origin/main", "pull request #12". */
export function targetName(f: ConflictForecast): string {
  if (f.target.kind === "pull-request") return `pull request #${f.target.number}`;
  return shortRef(f.reference);
}

export function shortRef(full: string): string {
  for (const p of ["refs/heads/", "refs/remotes/"]) if (full.startsWith(p)) return full.slice(p.length);
  return full;
}

/** The default branch without the remote's name ("main" for origin/main), else `targetName`. */
export function plainName(f: ConflictForecast): string {
  if (f.target.kind === "default-branch" || f.target.kind === "upstream") {
    const short = shortRef(f.reference);
    const slash = short.indexOf("/");
    return f.reference.startsWith("refs/remotes/") && slash > 0 ? short.slice(slash + 1) : short;
  }
  return targetName(f);
}

export function targetLabel(t: ForecastTarget): string {
  switch (t.kind) {
    case "upstream":
      return "Upstream";
    case "default-branch":
      return "Default branch";
    case "pull-request":
      return t.title ? `#${t.number} ${t.title}` : `Pull request #${t.number}`;
  }
}

const files = (n: number) => (n === 1 ? "1 file collides" : `${n} files collide`);

/** One sentence for a forecast: "2 files collide with main." */
export function summary(f: ConflictForecast): string {
  if (f.up_to_date) return `Up to date with ${targetName(f)}.`;
  if (f.conflicts > 0) return `${files(f.conflicts)} with ${plainName(f)}.`;
  if (f.fast_forward) return `${targetName(f)} can be taken over without a merge.`;
  return `Merges cleanly with ${targetName(f)}.`;
}

/** The merge of `f`'s other side into the current branch, for a dry run. */
export function mergeAction(f: ConflictForecast): GitAction {
  return { action: "merge", from: f.target.kind === "pull-request" ? f.reference : shortRef(f.reference) };
}

/** The forecasts that need attention: conflicts first, then local changes in the way. */
export function attention(r: ConflictRadar | null): ConflictForecast[] {
  if (!r) return [];
  return r.forecasts
    .filter((f) => f.conflicts > 0 || (f.uncommitted?.length ?? 0) > 0)
    .sort((a, b) => b.conflicts - a.conflicts);
}

export class RadarStore {
  #results = $state<Record<string, ConflictRadar>>({});
  /** Failures of the last request per repository, plain words. */
  errors = $state<Record<string, string>>({});
  refreshing = $state(false);
  #asked = new Set<string>();
  #timer: ReturnType<typeof setInterval> | null = null;

  constructor(readonly app: AppState) {}

  /** The latest result for `repo` (the active repository only); `null` until it is known. */
  get(repo: string): ConflictRadar | null {
    if (repo !== this.app.activeTab?.id) return null;
    const key = `${this.app.reloadCount}\n${repo}`;
    if (!this.#asked.has(key)) {
      this.#asked.add(key);
      queueMicrotask(() => void this.#load(repo, () => this.app.backend.radar.get()));
    }
    this.#poll();
    return this.#results[repo] ?? null;
  }

  /** Computes again now. */
  async refresh(repo: string): Promise<void> {
    this.refreshing = true;
    try {
      await this.#load(repo, () => this.app.backend.radar.refresh());
    } finally {
      this.refreshing = false;
    }
  }

  async #load(repo: string, call: () => Promise<ConflictRadar>): Promise<void> {
    try {
      const r = await call();
      // The tab may have changed meanwhile: the answer belongs to the tab it was asked for.
      if (repo !== this.app.activeTab?.id) return;
      this.#results = { ...this.#results, [repo]: r };
      if (this.errors[repo]) {
        const { [repo]: _, ...rest } = this.errors;
        this.errors = rest;
      }
    } catch (e) {
      this.errors = { ...this.errors, [repo]: e instanceof Error ? e.message : String(e) };
    }
  }

  #poll(): void {
    if (this.#timer || typeof setInterval === "undefined") return;
    this.#timer = setInterval(() => {
      const repo = this.app.activeTab?.id;
      if (repo) void this.#load(repo, () => this.app.backend.radar.get());
    }, POLL_MS);
  }

  dispose(): void {
    if (this.#timer) clearInterval(this.#timer);
    this.#timer = null;
  }
}

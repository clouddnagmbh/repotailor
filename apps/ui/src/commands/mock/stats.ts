// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `StatsApi` (wave 8, strand E) on the kit's in-memory Git: the numbers are worked out from
// its graph the way `rpt_app::stats` does from the repository (commits of the history of `HEAD`,
// author time in UTC, author counts and churn per file sorted by name or path, never by number).
// The mock has no line diffs for every commit, so the line counts come from the kit's file diffs
// of the newest commits only (as many as `CHURN_COMMITS`), and `?graph=<n>` (a synthetic history)
// gives a year of days to look at.

import type { GitApi } from "@tailor-kit/git-ui/api";
import type { GitGraphCommit } from "@tailor-kit/git-ui/types";

import { BackendError, type StatsApi } from "../backend";
import type { ActivityStats, AuthorStats, TabActivity, ChurnStats, FileChurn, StatsQuery } from "../types";

/** How many commits the mock looks into for churn (the core's limit is 20 000). */
const CHURN_COMMITS = 120;
/** The most commits the mock reads for a path filter. */
const PATH_SCAN = 2500;
const PAGE = 4000;

function inRange(q: StatsQuery | undefined, time: number): boolean {
  return (q?.since === undefined || time >= q.since) && (q?.until === undefined || time < q.until);
}

export class MockStats implements StatsApi {
  #cancelled = 0;

  constructor(private readonly git: () => GitApi) {}

  /** Stops the runs that are still going: the next check of a run in flight answers "cancelled". */
  async cancel(): Promise<void> {
    this.#cancelled++;
  }

  async #history(): Promise<GitGraphCommit[]> {
    const run = this.#cancelled;
    const page = await this.git().graph({ limit: PAGE });
    if (run !== this.#cancelled) throw new BackendError("invalid", "cancelled");
    // The history of `HEAD`: its first parents and the merged branches.
    const byId = new Map(page.commits.map((c) => [c.oid, c]));
    const head = page.refs.find((r) => r.current && r.kind === "local")?.target ?? page.refs.find((r) => r.current)?.target ?? page.commits[0]?.oid;
    const seen = new Set<string>();
    const todo = head ? [head] : [];
    while (todo.length > 0) {
      const id = todo.pop()!;
      if (seen.has(id)) continue;
      seen.add(id);
      for (const p of byId.get(id)?.parents ?? []) todo.push(p);
    }
    return page.commits.filter((c) => seen.has(c.oid));
  }

  /** The commits the query keeps (`git log -- path` for a path, by author time). */
  async #commits(q: StatsQuery | undefined): Promise<GitGraphCommit[]> {
    const all = (await this.#history()).filter((c) => inRange(q, c.time));
    const path = q?.path?.replace(/\/+$/, "");
    if (!path || path === "") return all;
    const keep: GitGraphCommit[] = [];
    for (const c of all.slice(0, PATH_SCAN)) {
      const files = await this.git().changes(c.parents[0] ?? null, c.oid);
      if (files.some((f) => `/${f.path.replace(/^\//, "")}`.startsWith(`${path}/`) || `/${f.path.replace(/^\//, "")}` === path)) keep.push(c);
    }
    return keep;
  }

  async activity(query?: StatsQuery): Promise<ActivityStats> {
    const commits = await this.#commits(query);
    const days = new Map<string, number>();
    const weekdays = [0, 0, 0, 0, 0, 0, 0];
    const hours = Array.from({ length: 24 }, () => 0);
    for (const c of commits) {
      const d = new Date(c.time * 1000);
      const day = d.toISOString().slice(0, 10);
      days.set(day, (days.get(day) ?? 0) + 1);
      weekdays[(d.getUTCDay() + 6) % 7]!++;
      hours[d.getUTCHours()]!++;
    }
    const times = commits.map((c) => c.time);
    return {
      total: commits.length,
      days: [...days.entries()].sort(([a], [b]) => (a < b ? -1 : 1)).map(([day, n]) => ({ day, commits: n })),
      weekdays: weekdays as ActivityStats["weekdays"],
      hours: hours as ActivityStats["hours"],
      ...(times.length > 0 ? { first: Math.min(...times), last: Math.max(...times) } : {}),
    };
  }

  /** V15. The mock has one demo history behind every tab; its window ends on the day of the
   *  newest commit (the demo history is fixed in the past), so the numbers never change. */
  async tabActivity(_tab: string): Promise<TabActivity> {
    const commits = await this.#history();
    const DAY = 86_400;
    const newest = Math.max(0, ...commits.map((c) => c.time));
    const last = Math.floor(newest / DAY);
    const days = Array.from({ length: 28 }, () => 0);
    for (const c of commits) {
      const i = Math.floor(c.time / DAY) - (last - 27);
      if (i >= 0 && i < 28) days[i]!++;
    }
    return { total: days.reduce((a, b) => a + b, 0), days };
  }

  async authors(query?: StatsQuery): Promise<AuthorStats> {
    const by = new Map<string, { name: string; email: string; commits: number }>();
    const commits = await this.#commits(query);
    for (const c of commits) {
      const key = `${c.author}\0${c.email}`;
      const e = by.get(key) ?? { name: c.author, email: c.email, commits: 0 };
      e.commits++;
      by.set(key, e);
    }
    return {
      total: commits.length,
      authors: [...by.values()].sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : a.email < b.email ? -1 : a.email > b.email ? 1 : 0)),
    };
  }

  async churn(query?: StatsQuery): Promise<ChurnStats> {
    const run = this.#cancelled;
    const commits = (await this.#commits(query)).filter((c) => c.parents.length <= 1);
    const files = new Map<string, FileChurn>();
    const path = query?.path?.replace(/\/+$/, "");
    for (const c of commits.slice(0, CHURN_COMMITS)) {
      if (run !== this.#cancelled) throw new BackendError("invalid", "cancelled");
      for (const f of await this.git().changes(c.parents[0] ?? null, c.oid)) {
        const p = `/${f.path.replace(/^\//, "")}`;
        if (path && p !== path && !p.startsWith(`${path}/`)) continue;
        let added = 0;
        let removed = 0;
        try {
          const diff = await this.git().fileDiff(c.parents[0] ?? null, c.oid, f.path);
          for (const h of diff.hunks) for (const l of h.lines) (l.kind === "added" ? added++ : l.kind === "removed" ? removed++ : 0);
        } catch {
          // A file the mock cannot diff counts no lines.
        }
        const e = files.get(p) ?? { path: p, commits: 0, added: 0, removed: 0, last_change: 0 };
        e.commits++;
        e.added += added;
        e.removed += removed;
        e.last_change = Math.max(e.last_change, c.time);
        files.set(p, e);
      }
    }
    return {
      files: [...files.values()].sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0)),
      ...(commits.length > CHURN_COMMITS ? { truncated: true } : {}),
    };
  }
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `SyncOverviewApi` (wave 8, strand D): the numbers and commit lists come from the mock
// Git's graph, so every state of the sync cluster the kit's scenarios make (`ahead`, `behind`,
// `diverged`, `unpublished`, `no-remote`, `detached`) shows up as the real core would report it:
// `ahead`/`behind` are the set differences of the two tips, `base` the newest common commit,
// `touched_both` the intersection of the files both sides changed since the base. `big` makes a
// long diverged state (the `sync_popover` measurement: `?syncbig=1000`).

import type { GitApi } from "@tailor-kit/git-ui/api";
import type { GitGraphCommit, GitRef } from "@tailor-kit/git-ui/types";

import { BackendError, type SyncOverviewApi } from "../backend";
import type { CommitBrief, SyncOverview } from "../types";

/** The most commits listed per side (`rpt_app::sync_overview::MAX_COMMITS`). */
const CAP = 200;

const brief = (c: GitGraphCommit): CommitBrief => ({ id: c.oid, summary: c.summary, author: c.author, unix: c.time });

export class MockSyncOverview implements SyncOverviewApi {
  /** More than 0: this many commits on each side of a diverged branch (for the measurement). */
  big = 0;
  /** Set to make the next call fail (a read error). */
  fail: string | null = null;

  constructor(private readonly git: () => GitApi) {}

  async get(branch?: string, against?: string): Promise<SyncOverview> {
    if (this.fail) throw new BackendError("git", this.fail);
    const now = Math.floor(Date.now() / 1000);
    if (this.big > 0) return bigOverview(this.big, now);
    const git = this.git();
    const [refs, page, status] = await Promise.all([git.refs(), git.graph({ limit: 5000 }), git.status()]);
    const find = (name: string): GitRef | undefined => refs.find((r) => r.name === name || r.full === name);
    const name = branch ?? status.branch ?? "";
    const empty = (upstream?: string): SyncOverview => ({
      branch: name,
      ...(upstream ? { upstream } : {}),
      ahead: 0,
      behind: 0,
      incoming: [],
      outgoing: [],
      touched_both: [],
    });
    if (!name) return empty();
    const mine = find(name);
    if (!mine) throw new BackendError("git", `“${name}” is not a branch or commit of this repository.`);
    let other: GitRef | undefined;
    let upstream: string | undefined;
    if (against) {
      other = find(against);
      if (!other) throw new BackendError("git", `“${against}” is not a branch or commit of this repository.`);
      upstream = against;
    } else {
      upstream = branch ? mine.upstream : (status.upstream ?? undefined);
      other = upstream ? find(upstream) : undefined;
      if (!other) return empty();
    }
    const order = new Map(page.commits.map((c, i) => [c.oid, i]));
    const byId = new Map(page.commits.map((c) => [c.oid, c]));
    const ancestors = (tip: string): Set<string> => {
      const seen = new Set<string>();
      const stack = [tip];
      while (stack.length > 0) {
        const id = stack.pop()!;
        if (seen.has(id)) continue;
        seen.add(id);
        for (const p of byId.get(id)?.parents ?? []) stack.push(p);
      }
      return seen;
    };
    const a = ancestors(mine.target);
    const b = ancestors(other.target);
    const only = (x: Set<string>, y: Set<string>) =>
      [...x]
        .filter((id) => !y.has(id))
        .sort((p, q) => (byId.get(q)?.time ?? 0) - (byId.get(p)?.time ?? 0) || (order.get(p) ?? 0) - (order.get(q) ?? 0))
        .flatMap((id) => (byId.has(id) ? [byId.get(id)!] : []));
    const outgoing = only(a, b);
    const incoming = only(b, a);
    const common = [...a].filter((id) => b.has(id)).sort((p, q) => (order.get(p) ?? 0) - (order.get(q) ?? 0));
    const base = common[0];
    let touched: string[] = [];
    if (base && outgoing.length > 0 && incoming.length > 0) {
      const files = async (to: string) => new Set((await git.changes(base, to)).map((f) => f.path));
      const [x, y] = await Promise.all([files(mine.target), files(other.target)]);
      touched = [...x].filter((p) => y.has(p)).sort();
    }
    return {
      branch: name,
      upstream,
      ahead: outgoing.length,
      behind: incoming.length,
      incoming: incoming.slice(0, CAP).map(brief),
      outgoing: outgoing.slice(0, CAP).map(brief),
      ...(base ? { base } : {}),
      touched_both: touched,
      ...(against ? {} : { fetched_at: now - 12 }),
    };
  }
}

function bigOverview(n: number, now: number): SyncOverview {
  const side = (prefix: string, author: string): CommitBrief[] =>
    Array.from({ length: Math.min(n, CAP) }, (_, i) => ({
      id: `${prefix}${String(i).padStart(8, "0")}`.padEnd(40, "0"),
      summary: `${prefix === "a" ? "Local" : "Remote"} change number ${n - i}`,
      author,
      unix: now - 60 * (i + 1),
    }));
  return {
    branch: "main",
    upstream: "origin/main",
    ahead: n,
    behind: n,
    incoming: side("b", "Grace Hopper"),
    outgoing: side("a", "Ada Lovelace"),
    base: "4f4a40b".padEnd(40, "0"),
    touched_both: ["/src/login.ts"],
    fetched_at: now - 12,
  };
}

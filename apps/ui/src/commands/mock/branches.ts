// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `BranchesApi` (wave 8, strand B): the rows of the branch switcher computed from the
// kit's mock Git, in the order and with the rules of `rpt_app::branches_overview` (the Rust tests
// compare that with real `git`): every local branch, every remote branch without a local
// counterpart, ahead/behind from the refs, author and time from the commits, the parked count
// from the mock parking, and the order previous / ten most recently used / local by last commit
// / remote.
//
// The mock Git has no reflog of checkouts, so the mock remembers which branch was checked out
// whenever it was asked: a switch between two asks is seen as a move of `HEAD`. That is what the
// switcher does anyway (it asks when it opens). `seed` adds branches that only exist for a
// measurement or a demo (`?branches=<n>` in the harness).

import type { MockGit } from "@tailor-kit/git-ui/mock";

import type { BranchesApi } from "../backend";
import type { BranchOverview } from "../types";
import type { MockParking } from "./parking";

/** Branches checked out in the mock, the newest first. */
interface Visit {
  name: string;
  time: number;
}

const RECENT = 10;

export class MockBranches implements BranchesApi {
  readonly #git: () => MockGit;
  readonly #parking: () => MockParking;
  #visits: Visit[] = [];
  #extra: BranchOverview[] = [];
  /** Time source; the tests make it steady. */
  now = () => Math.floor(Date.now() / 1000);

  constructor(git: () => MockGit, parking: () => MockParking = () => undefined as unknown as MockParking) {
    this.#git = git;
    this.#parking = parking;
  }

  /** Rows that exist only for a demo or a measurement; listed as they are, after the real ones. */
  seed(rows: BranchOverview[]): void {
    this.#extra = rows.map((r) => ({ ...r, last_commit: { ...r.last_commit } }));
  }

  /** `n` made-up branches, half of them remote, with authors and commit times spread out. */
  static synthetic(n: number, now: number): BranchOverview[] {
    const authors = ["Ada Lovelace", "Grace Hopper", "Alan Turing", "Linus Torvalds", "Margaret Hamilton"];
    return Array.from({ length: n }, (_, i) => {
      const remote = i % 2 === 1;
      const name = `${remote ? "origin/" : ""}team-${i % 40}/feature-${i}-${(i * 7919).toString(36)}`;
      return {
        name,
        kind: remote ? "remote" : "local",
        ahead: remote ? 0 : i % 5,
        behind: remote ? 0 : i % 3,
        last_commit: { unix: now - (i % 400) * 86_400 - i, author: authors[i % authors.length]! },
        current: false,
      } as BranchOverview;
    });
  }

  async list(): Promise<BranchOverview[]> {
    const git = this.#git();
    const [refs, page] = await Promise.all([git.refs(), git.graph({ limit: 1000 })]);
    const commits = new Map(page.commits.map((c) => [c.oid, c]));
    const parked = new Map<string, number>();
    const parking = this.#parking();
    if (parking) for (const p of await parking.list()) if (p.files.length > 0) parked.set(p.branch, p.files.length);

    const locals = refs.filter((r) => r.kind === "local");
    const current = locals.find((r) => r.current)?.name ?? null;
    const now = this.now();
    if (current && this.#visits[0]?.name !== current) this.#visits.unshift({ name: current, time: now });
    const used = new Map<string, number>();
    for (const v of this.#visits) if (!used.has(v.name)) used.set(v.name, v.time);
    const previous = this.#visits.map((v) => v.name).find((n) => n !== current && locals.some((l) => l.name === n));

    const taken = new Set(locals.map((l) => l.name));
    const tracked = new Set(locals.map((l) => l.upstream).filter((u): u is string => !!u));
    const rows: BranchOverview[] = [];
    for (const r of refs) {
      if (r.kind !== "local" && r.kind !== "remote") continue;
      const local = r.kind === "local";
      if (!local && (taken.has(r.name.slice(r.name.indexOf("/") + 1)) || tracked.has(r.name))) continue;
      const c = commits.get(r.target);
      const row: BranchOverview = {
        name: r.name,
        kind: r.kind,
        ahead: local ? r.ahead : 0,
        behind: local ? r.behind : 0,
        last_commit: { unix: c ? Math.floor(c.time / (c.time > 1e11 ? 1000 : 1)) : 0, author: c?.author ?? "" },
        current: r.current,
      };
      if (local && r.upstream) row.upstream = r.upstream;
      const n = local ? parked.get(r.name) : undefined;
      if (n) row.parked = n;
      const u = local ? used.get(r.name) : undefined;
      if (u !== undefined) row.last_used = u;
      if (local && r.name === previous) row.previous = true;
      rows.push(row);
    }
    return order([...rows, ...this.#extra.map((r) => ({ ...r }))]);
  }
}

/** The order of `branches_list`: previous, the ten most recently used, local by last commit,
 *  remote by last commit; names settle ties. */
export function order(rows: BranchOverview[]): BranchOverview[] {
  const byCommit = (a: BranchOverview, b: BranchOverview) => b.last_commit.unix - a.last_commit.unix || a.name.localeCompare(b.name);
  const previous = rows.filter((r) => r.previous);
  const recent = rows
    .filter((r) => r.kind === "local" && !r.previous && r.last_used !== undefined)
    .sort((a, b) => b.last_used! - a.last_used! || byCommit(a, b));
  const head = recent.slice(0, RECENT);
  const taken = new Set([...previous, ...head]);
  const rest = rows
    .filter((r) => !taken.has(r))
    .sort((a, b) => Number(a.kind === "remote") - Number(b.kind === "remote") || byCommit(a, b));
  return [...previous, ...head, ...rest];
}

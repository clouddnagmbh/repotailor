// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `ForcePushApi` (wave 3, strand B), with the rules of `rpt_app::lease` on the kit mock's
// Git: the plan lists the commits the server loses, the lease is the remote tip as last fetched,
// a protected branch (in memory: the default `main`, `master`, `release/*`, own patterns, or
// none) and a lease that was never integrated here (`--force-if-includes`) block it; the push is
// refused while the server has anything but the lease. The kit mock has no reflog: a commit
// counts as integrated when the branch contains it or the mock's journal shows the branch on it
// once. The push changes the mock's server and remote-tracking branch, so the undo mock sees it
// as one operation and ⌘/Ctrl+Z puts both back.

import type { MockGit } from "@tailor-kit/git-ui/mock";
import type { GitBlock, GitCommit, GitPlan } from "@tailor-kit/git-ui/types";

import { BackendError, type ForcePushApi } from "../backend";
import type { ForcePushPlan, ForcePushRequest, Operation, OperationResult, ProtectedBranches } from "../types";

const DEFAULT = ["main", "master", "release/*"];

/** `*` stands for any run of characters without `/`. */
export function protectedGlob(pattern: string, name: string): boolean {
  const re = new RegExp(`^${pattern.split("*").map((p) => p.replace(/[.+?^${}()|[\]\\]/g, "\\$&")).join("[^/]*")}$`);
  return re.test(name);
}

interface Core {
  store: Map<string, { oid: string; parents: string[]; message: string; author: string; time: number }>;
  branchesMap: Map<string, string | null>;
  current: string | null;
  tracking: Set<string>;
  fetched: Map<string, string>;
  remote: Map<string, string> | null;
  journal: { entry: { refs: { name: string; before?: string | null; after?: string | null }[] } }[];
}

let seq = 0;

export class MockForcePush implements ForcePushApi {
  readonly #git: () => MockGit;
  #protected: ProtectedBranches = { patterns: [...DEFAULT], source: "default" };
  /** Commits a branch pointed to once (what the mock remembers in place of a reflog). */
  readonly #seen = new Map<string, Set<string>>();

  /** `git`: the kit mock's Git of the backend (read when asked, as the backend creates it). */
  constructor(git: () => MockGit) {
    this.#git = git;
  }

  get #core(): Core {
    return this.#git() as unknown as Core;
  }

  /** The harness: the branch pointed at `oid` before (as a reflog entry would say). */
  remember(branch: string, oid: string): void {
    const set = this.#seen.get(branch) ?? new Set<string>();
    set.add(oid);
    this.#seen.set(branch, set);
  }

  /** The harness (`?rewritten=1`): `branch` is pushed with one commit and then rewritten here
   *  (that commit replaced by another one), so it and `origin/<branch>` went apart and only a
   *  force push sends it. Checks the branch out. */
  seedRewritten(branch = "feature/login"): void {
    const c = this.#core;
    const git = this.#git();
    const base = c.branchesMap.get(c.current ?? "main") ?? null;
    c.branchesMap.set(branch, base);
    c.current = branch;
    const pushed = git.localCommit({ "login.txt": "login\n" }, "Add login", "Ada Lovelace");
    c.remote?.set(branch, pushed);
    c.fetched.set(branch, pushed);
    c.tracking.add(branch);
    this.remember(branch, pushed);
    c.branchesMap.set(branch, base);
    git.localCommit({ "login.txt": "login, reviewed\n" }, "Add login (reviewed)", "Ada Lovelace");
  }

  async protected(): Promise<ProtectedBranches> {
    return { patterns: [...this.#protected.patterns], source: this.#protected.source };
  }

  async setProtected(branches: ProtectedBranches): Promise<ProtectedBranches> {
    const patterns: string[] = [];
    for (const raw of branches.patterns) {
      const p = raw.trim();
      if (p === "" || /[\s"\\#;~^:?[]/.test(p)) throw new BackendError("invalid", `"${raw}" cannot be a pattern.`);
      if (!patterns.includes(p)) patterns.push(p);
    }
    this.#protected = branches.source === "default" ? { patterns: [...DEFAULT], source: "default" } : { patterns, source: "repository" };
    return this.protected();
  }

  #ancestors(tip: string): Set<string> {
    const out = new Set<string>();
    const todo = [tip];
    while (todo.length > 0) {
      const id = todo.pop()!;
      if (out.has(id)) continue;
      out.add(id);
      todo.push(...(this.#core.store.get(id)?.parents ?? []));
    }
    return out;
  }

  #integrated(branch: string, local: string, expect: string): boolean {
    if (this.#ancestors(local).has(expect)) return true;
    const name = `refs/heads/${branch}`;
    const once = new Set(this.#seen.get(branch) ?? []);
    for (const j of this.#core.journal) {
      for (const r of j.entry.refs) {
        if (r.name !== name) continue;
        if (r.before) once.add(r.before);
        if (r.after) once.add(r.after);
      }
    }
    return [...once].some((id) => this.#ancestors(id).has(expect));
  }

  async plan(request: ForcePushRequest): Promise<ForcePushPlan> {
    const c = this.#core;
    const branch = request.branch ?? c.current ?? "";
    const local = c.branchesMap.get(branch) ?? null;
    const tracked = c.fetched.get(branch) ?? null;
    const expect = request.expect.trim() !== "" ? request.expect.trim() : (tracked ?? "");
    const shown = `origin/${branch}`;
    const block = (reason: GitBlock["reason"], message: string): GitBlock => ({ reason, message });
    let blocked: GitBlock | undefined;
    const stop = (b: GitBlock) => (blocked ??= b);
    if (!local) stop(block("not-found", `There is no branch ${branch}.`));
    else if (!c.remote || !c.tracking.has(branch)) stop(block("no-upstream", `${branch} is not on the server yet. Publish it first.`));
    const pattern = this.#protected.patterns.find((p) => protectedGlob(p, branch));
    if (pattern) stop(block("protected", `${branch} is protected (${pattern}): it is never force pushed. Bring both sides together with a merge instead.`));
    let overwritten: GitCommit[] = [];
    let integrated = true;
    if (local && expect) {
      const mine = this.#ancestors(local);
      overwritten = [...this.#ancestors(expect)]
        .filter((id) => !mine.has(id))
        .map((id) => c.store.get(id))
        .filter((x) => x !== undefined)
        .sort((a, b) => b.time - a.time)
        .map((x) => ({ oid: x.oid, summary: x.message.split("\n")[0] ?? "", author: x.author, time: x.time }));
      if (expect === local) stop(block("nothing-to-do", "Nothing to send: the server has all your commits."));
      integrated = this.#integrated(branch, local, expect);
      if (!integrated) {
        stop(
          block(
            "rejected",
            `Someone pushed to ${shown} in the meantime: ${overwritten.length} ${overwritten.length === 1 ? "commit" : "commits"} there never were in your ${branch}. Get them first (pull or rebase), then push again.`,
          ),
        );
      }
    }
    const n = overwritten.length;
    const plan: GitPlan = {
      action: { action: "force-push", ...(request.branch ? { branch: request.branch } : {}), expect },
      steps: [
        expect
          ? n > 0
            ? `Replaces ${shown} with your ${branch}, only while it still is ${expect.slice(0, 7)}: ${n} ${n === 1 ? "commit there goes" : "commits there go"} away (a backup keeps them).`
            : `Sends ${branch} to ${shown}, only while ${shown} still is ${expect.slice(0, 7)}.`
          : `Sends ${branch} to ${shown}, only while ${shown} does not exist there yet.`,
        `Undo puts ${shown} back where it was, as long as nobody pushed on top.`,
      ],
      refs: [{ name: `refs/remotes/origin/${branch}`, before: tracked, after: local }],
      network: true,
      backup: expect !== "",
      undoable: true,
      destructive: false,
      ...(blocked ? { blocked } : {}),
    } as GitPlan;
    return {
      branch,
      remote: "origin",
      remote_ref: `refs/heads/${branch}`,
      expect,
      local: local ?? "",
      overwritten,
      integrated,
      plan,
    };
  }

  async push(request: ForcePushRequest): Promise<OperationResult> {
    const c = this.#core;
    if (request.expect.trim() === "" && c.fetched.has(request.branch ?? c.current ?? "")) {
      throw new BackendError("invalid", "Plan the force push first: the lease is the tip you saw.");
    }
    const p = await this.plan(request);
    if (p.plan.blocked) throw new BackendError("git", p.plan.blocked.message);
    const server = c.remote?.get(p.branch) ?? "";
    if (server !== p.expect) {
      throw new BackendError(
        "git",
        `origin/${p.branch} changed since you looked: someone pushed in the meantime. Nothing was sent. Fetch, look at their commits, then plan again.`,
      );
    }
    c.remote!.set(p.branch, p.local);
    c.fetched.set(p.branch, p.local);
    const message = `Replaced origin/${p.branch} with your ${p.branch} (a backup keeps what was there).`;
    const operation: Operation = {
      id: `mock-lease-${++seq}`,
      action: "force-push",
      summary: `Force pushed ${p.branch} with lease`,
      time: Math.floor(Date.now() / 1000),
      source: "app",
      worktree: "main",
      refs: [{ name: `refs/remotes/origin/${p.branch}`, before: p.expect || null, after: p.local }],
      undoable: true,
      interrupted: false,
    } as Operation;
    return { message, operation, reload: true };
  }
}

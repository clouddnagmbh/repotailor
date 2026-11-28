// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// What the rebase parts share (wave 3, strand A): the app (bound when the extension is created;
// the kit's views get no context), the rebase in progress and the current branch of the active
// repository, and the flows that open the editor. Reads are cheap and synchronous, so the kit's
// extension points (called inside `$derived`) can use them; requests and writes happen in a
// microtask, never inside a derivation. Nothing is stored here: a rebase in progress is
// `.git/rebase-merge/`, the repository is the truth (product principle 1).

import type { ExtensionDeps } from "../extensions";
import { undoController } from "../undo/undo-state.svelte";
import type { RebaseOutcome, RebaseProgress, RebaseRequest } from "../commands/types";

export const EDITOR_VIEW = "rebase/editor";
export const PROGRESS_VIEW = "rebase/progress";
/** How often the open views ask for a rebase someone else started or continued (`git rebase`). */
export const POLL_MS = 5000;

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

export interface Place {
  /** The local branch checked out, `null`: detached or unknown. */
  branch: string | null;
  /** Its upstream (`origin/main`), if it has one. */
  upstream: string | null;
}

export class RebaseStore {
  #progress = $state<Record<string, RebaseProgress | null>>({});
  #place = $state<Record<string, Place>>({});
  #asked = new Set<string>();
  #timer: ReturnType<typeof setInterval> | null = null;

  constructor(readonly deps: ExtensionDeps) {}

  get app() {
    return this.deps.app;
  }

  /** The rebase in progress in `repo` (the active repository only); `null` when there is none or it is not known yet. */
  get(repo: string): RebaseProgress | null {
    this.#touch(repo);
    return this.#progress[repo] ?? null;
  }

  /** Where the active repository stands. */
  place(repo: string): Place {
    this.#touch(repo);
    return this.#place[repo] ?? { branch: null, upstream: null };
  }

  #touch(repo: string): void {
    if (repo !== this.app.activeTab?.id) return;
    const key = `${this.app.reloadCount}\n${repo}`;
    if (!this.#asked.has(key)) {
      this.#asked.add(key);
      queueMicrotask(() => void this.refresh(repo));
    }
    this.#poll();
  }

  /** Reads both again. */
  async refresh(repo: string = this.app.activeTab?.id ?? ""): Promise<void> {
    if (!repo) return;
    const backend = this.app.backend;
    const [progress, refs] = await Promise.all([backend.rebase.progress().catch(() => null), backend.git.refs().catch(() => [])]);
    // The tab may have changed meanwhile: the answer belongs to the tab it was asked for.
    if (repo !== this.app.activeTab?.id) return;
    const current = refs.find((r) => r.kind === "local" && r.current);
    this.#progress = { ...this.#progress, [repo]: progress };
    this.#place = { ...this.#place, [repo]: { branch: current?.name ?? null, upstream: current?.upstream ?? null } };
  }

  #poll(): void {
    if (this.#timer || typeof setInterval === "undefined") return;
    this.#timer = setInterval(() => {
      const repo = this.app.activeTab?.id;
      if (repo) void this.refresh(repo);
    }, POLL_MS);
  }

  dispose(): void {
    if (this.#timer) clearInterval(this.#timer);
    this.#timer = null;
  }

  // ---- flows ----

  fail(e: unknown): void {
    this.app.error = message(e);
  }

  /** Opens the editor on `request`; `order` (commit ids, oldest first) prefills the order. */
  openEditor(request: RebaseRequest, order?: string[]): void {
    this.deps.views.open({ kind: "extension", id: EDITOR_VIEW, props: { request, ...(order ? { order } : {}) } });
  }

  openProgress(): void {
    this.deps.views.open({ kind: "extension", id: PROGRESS_VIEW, props: {} });
  }

  /** What every write ends with: the views read again, the "Undo" hint shows, a rebase that stopped shows its banner. */
  async settle(out: { stopped?: RebaseProgress } | null): Promise<void> {
    await this.app.reload();
    await this.refresh();
    void undoController(this.app).refresh(true);
    if (out?.stopped) this.openProgress();
  }

  /** The undo log must have looked before a write, or the write would be where it starts. */
  async baseline(): Promise<void> {
    await undoController(this.app).refresh(false);
  }

  /** "Pull with rebase": fetch, then replay the local commits on the upstream. */
  async pull(): Promise<void> {
    try {
      await this.baseline();
      const out: RebaseOutcome = await this.app.backend.rebase.pull();
      await this.settle(out);
    } catch (e) {
      this.fail(e);
    }
  }
}

const stores = new WeakMap<object, RebaseStore>();

/** The one store of an app. */
export function rebaseStore(deps: ExtensionDeps): RebaseStore {
  let s = stores.get(deps.app);
  if (!s) {
    s = new RebaseStore(deps);
    stores.set(deps.app, s);
  }
  return s;
}

let bound: RebaseStore | null = null;

/** The store the views use (they are mounted by the kit and get no context). */
export function bindRebase(deps: ExtensionDeps): RebaseStore {
  bound = rebaseStore(deps);
  return bound;
}

export function boundRebase(): RebaseStore {
  if (!bound) throw new Error("the rebase is not bound to an app");
  return bound;
}

/** "Rebasing main onto 1a2b3c4": the two names of a rebase in progress. */
export function headline(p: RebaseProgress): string {
  const onto = /^[0-9a-f]{40}$/.test(p.onto) ? p.onto.slice(0, 7) : p.onto;
  return `Rebasing ${p.branch ?? "HEAD"} onto ${onto}`;
}

/** The step that stopped, counted from 1, and how many there are. */
export function position(p: RebaseProgress): { at: number; of: number } {
  return { at: p.done.length + 1, of: p.done.length + 1 + p.todo.length };
}

/** Why it stopped, in plain words. */
export function why(p: RebaseProgress): string {
  switch (p.stop) {
    case "conflict":
      return p.conflicts?.length ? `Conflict in ${p.conflicts.length === 1 ? "1 file" : `${p.conflicts.length} files`}: resolve it, then continue.` : "Conflict: resolve it, then continue.";
    case "edit":
      return "Stopped to edit this commit: change what you need, then continue.";
    case "message":
      return "This commit needs its new message.";
    default:
      return "Stopped. Continue when you are ready, or abort.";
  }
}

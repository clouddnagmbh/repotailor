// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The state of the changes view (wave 8, strand C): the working copy, the diff of the file shown,
// what is ticked for the commit and the commit itself. One per app. Nothing is stored: the
// repository is the truth (principle 1); what is ticked lives until the next reload and is
// dropped for a file whose diff changed underneath. Every write is a core operation through the
// backend (`commit`, `apply`, `stage`…), so it has a plan, a backup and an undo (principle 3).

import { commitMessage, mergeMessage, pushMessage } from "@tailor-kit/git-ui";
import { diffCounts, type LineCounts } from "@tailor-kit/git-ui";
import type { GitDiff, GitIndexDiff, GitStatus, GitWorkingCopy, GitWorkingFile, SecretFinding } from "@tailor-kit/git-ui/types";

import { untrack } from "svelte";

import type { AppState } from "../state/app.svelte";
import { choosable, toPatch } from "../staging/model";
import {
  EMPTY,
  bare,
  chosenKeys,
  commitPaths,
  commitProblem,
  commitSet,
  countOf,
  lineChoosable,
  needsIndex,
  order,
  pathsOf,
  prune,
  step,
  tickOf,
  toggleFile,
  toggleHunkChoice,
  toggleLineChoice,
  type Choice,
  type CommitSet,
  type Tick,
} from "./model";

/** How many files get their +/- bar (each costs one diff). */
export const BAR_LIMIT = 40;

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
const kindOf = (e: unknown): string | undefined => (e as { kind?: string } | null)?.kind;

export class ChangesState {
  copy = $state<GitWorkingCopy | null>(null);
  status = $state<GitStatus | null>(null);
  loadError = $state<string | null>(null);
  selected = $state<string | null>(null);
  choice = $state<Choice>(EMPTY);
  /** The diff of the selected file: what is not in the index, and what is. */
  diff = $state<{ unstaged: GitIndexDiff | null; staged: GitIndexDiff | null; error: string | null; loading: boolean }>({
    unstaged: null,
    staged: null,
    error: null,
    loading: false,
  });
  /** Lines added and removed per file, for the bars; filled in the background. */
  counts = $state<Record<string, LineCounts>>({});
  message = $state("");
  amend = $state(false);
  busy = $state<string | null>(null);
  error = $state<string | null>(null);
  result = $state<string | null>(null);
  findings = $state<SecretFinding[]>([]);
  /** The name the next commit is made as; `null` while unknown or when none is set. */
  who = $state<string | null>(null);
  /** Waiting for name and email before the commit. */
  identity = $state<{ name: string; email: string } | null>(null);
  /** Waiting for HTTPS credentials of `host`, then pushes again. */
  credentials = $state<{ host: string; user: string; password: string } | null>(null);
  /** The message the user had typed before "Amend" loaded the last one. */
  #typed = "";
  #token = 0;
  #diffToken = 0;
  #countToken = 0;
  /** The `old:new` ids of the diffs the choice was made on. */
  #sigs: Record<string, string> = {};
  #pendingRetry: (() => Promise<void>) | null = null;
  #prefilledMerge: string | null = null;

  constructor(readonly app: AppState) {
    // The state follows the app for as long as the app lives (the main area asks it whether the
    // working tree is dirty even while the history is shown).
    $effect.root(() => {
      let tab: string | null | undefined;
      $effect(() => {
        const now = app.activeTab?.id ?? null;
        void app.reloadCount;
        untrack(() => {
          if (tab !== undefined && tab !== now) this.#reset();
          tab = now;
          if (now !== null) void this.refresh();
          else this.copy = null;
        });
      });
    });
  }

  /** Another repository: what was ticked and typed belongs to the one before. */
  #reset(): void {
    this.copy = null;
    this.status = null;
    this.selected = null;
    this.choice = EMPTY;
    this.counts = {};
    this.message = "";
    this.amend = false;
    this.error = null;
    this.result = null;
    this.findings = [];
    this.identity = null;
    this.credentials = null;
    this.#sigs = {};
    this.diff = { unstaged: null, staged: null, error: null, loading: false };
  }

  get git() {
    return this.app.backend.git;
  }

  files = $derived(this.copy?.files ?? []);
  ordered = $derived(order(this.files));
  conflicted = $derived(this.files.filter((f) => f.state === "conflicted"));
  current = $derived(this.files.find((f) => f.path === this.selected) ?? null);
  merging = $derived(this.status?.merging ?? false);
  /** The diffs the choice is made on, by path (only the selected file's is loaded). */
  diffs = $derived<Record<string, GitDiff | undefined>>(this.selected && this.diff.unstaged ? { [this.selected]: this.diff.unstaged.diff } : {});
  set = $derived<CommitSet>(commitSet(this.files, this.choice, this.diffs));
  count = $derived(countOf(this.set));
  paths = $derived(commitPaths(this.set));
  problem = $derived(
    commitProblem({ message: this.message, count: this.count, amend: this.amend, conflicted: this.conflicted.length, merging: this.merging }),
  );
  canCommit = $derived(this.busy === null && this.problem === null);
  unpublished = $derived((this.copy?.ahead ?? 0) > 0 || !this.copy?.upstream);

  tick(f: GitWorkingFile): Tick {
    return tickOf(f, this.choice, f.path === this.selected ? (this.diff.unstaged?.diff ?? null) : null);
  }

  // ---- reading ----

  /** Reads the working copy again (after every reload of the app, a commit, a discard…). */
  async refresh(): Promise<void> {
    const token = ++this.#token;
    try {
      const [copy, status] = await Promise.all([this.git.workingCopy(), this.git.status().catch(() => null)]);
      if (token !== this.#token) return;
      this.copy = copy;
      this.status = status;
      this.loadError = null;
      const valid = (path: string) => this.#sigs[path] === undefined || this.#sigs[path] === this.#sigOf(path);
      this.choice = prune(this.choice, copy.files, valid);
      if (this.selected !== null && !copy.files.some((f) => f.path === this.selected)) this.selected = null;
      if (this.selected === null) this.selected = order(copy.files)[0]?.path ?? null;
      // A merge's message is Git's, offered once for an empty field.
      if (status?.merging && this.#prefilledMerge !== `${status.branch}:${status.upstream}`) {
        this.#prefilledMerge = `${status.branch}:${status.upstream}`;
        if (this.message.trim() === "") this.message = mergeMessage(status);
      }
      if (!status?.merging) this.#prefilledMerge = null;
      await this.loadDiff();
      void this.loadCounts(copy.files, token);
      void this.loadWho();
    } catch (e) {
      if (token === this.#token) this.loadError = message(e);
    }
  }

  async loadWho(): Promise<void> {
    try {
      const identity = await this.git.identity();
      this.who = identity?.name ?? null;
    } catch {
      this.who = null;
    }
  }

  #sigOf(path: string): string | undefined {
    const d = path === this.selected ? this.diff.unstaged : null;
    return d ? `${d.old}:${d.new}` : undefined;
  }

  /** The diff of the selected file. */
  async loadDiff(): Promise<void> {
    const token = ++this.#diffToken;
    const f = this.current;
    if (!f || f.state === "conflicted") {
      this.diff = { unstaged: null, staged: null, error: null, loading: false };
      return;
    }
    this.diff.loading = true;
    try {
      const [unstaged, staged] = await Promise.all([
        f.unstaged ? this.git.indexDiff(f.path, "unstaged") : Promise.resolve(null),
        f.staged !== undefined ? this.git.indexDiff(f.path, "staged") : Promise.resolve(null),
      ]);
      if (token !== this.#diffToken) return;
      const sig = unstaged ? `${unstaged.old}:${unstaged.new}` : "";
      // The file changed under the choice made on it: that choice is void.
      if (this.#sigs[f.path] !== undefined && this.#sigs[f.path] !== sig && this.choice.skipped[f.path]) {
        const skipped = { ...this.choice.skipped };
        delete skipped[f.path];
        this.choice = { excluded: this.choice.excluded, skipped };
      }
      this.#sigs[f.path] = sig;
      this.diff = { unstaged, staged, error: null, loading: false };
      this.#countOf(f.path, unstaged, staged);
    } catch (e) {
      if (token === this.#diffToken) this.diff = { unstaged: null, staged: null, error: message(e), loading: false };
    }
  }

  #countOf(path: string, unstaged: GitIndexDiff | null, staged: GitIndexDiff | null): void {
    const a = unstaged ? diffCounts(unstaged.diff) : { added: 0, removed: 0 };
    const b = staged ? diffCounts(staged.diff) : { added: 0, removed: 0 };
    this.counts = { ...this.counts, [path]: { added: a.added + b.added, removed: a.removed + b.removed } };
  }

  /** The bars of the files, one diff after the other, for the first `BAR_LIMIT`. */
  async loadCounts(files: readonly GitWorkingFile[], token: number): Promise<void> {
    const mine = ++this.#countToken;
    for (const f of order(files).slice(0, BAR_LIMIT)) {
      if (mine !== this.#countToken || token !== this.#token) return;
      if (f.state === "conflicted" || f.path === this.selected) continue;
      try {
        const [u, s] = await Promise.all([
          f.unstaged ? this.git.indexDiff(f.path, "unstaged") : Promise.resolve(null),
          f.staged !== undefined ? this.git.indexDiff(f.path, "staged") : Promise.resolve(null),
        ]);
        if (mine !== this.#countToken) return;
        this.#countOf(f.path, u, s);
      } catch {
        // A file without a diff (binary, vanished) simply has no bar.
      }
    }
  }

  select(path: string | null): void {
    if (path === this.selected) return;
    this.selected = path;
    void this.loadDiff();
  }

  move(delta: number): void {
    this.select(step(this.files, this.selected, delta));
  }

  // ---- ticking ----

  tickFile(f: GitWorkingFile, on: boolean): void {
    this.choice = toggleFile(this.choice, f, on);
  }

  /** Ticks the file when it is not, else leaves it out (Space). */
  toggle(f: GitWorkingFile): void {
    this.tickFile(f, this.tick(f) === "none");
  }

  tickLine(hunk: number, line: number): void {
    const f = this.current;
    const diff = this.diff.unstaged?.diff;
    if (!f || !diff || !lineChoosable(f)) return;
    this.choice = toggleLineChoice(this.choice, f, diff, hunk, line);
  }

  tickHunk(hunk: number): void {
    const f = this.current;
    const diff = this.diff.unstaged?.diff;
    if (!f || !diff || !lineChoosable(f)) return;
    this.choice = toggleHunkChoice(this.choice, f, diff, hunk);
  }

  /** The ticked lines of the shown diff. */
  get ticked(): Set<string> {
    const f = this.current;
    const diff = this.diff.unstaged?.diff;
    return f && diff ? chosenKeys(f, this.choice, diff) : new Set();
  }

  // ---- writing (each is an operation of the core) ----

  async #act(name: string, run: () => Promise<void>): Promise<boolean> {
    this.busy = name;
    this.error = null;
    this.result = null;
    try {
      await run();
      return true;
    } catch (e) {
      if (kindOf(e) === "git-auth") {
        this.credentials = { host: message(e), user: "", password: "" };
        this.#pendingRetry = async () => void (await this.#act(name, run));
      } else this.error = message(e);
      return false;
    } finally {
      this.busy = null;
    }
  }

  /** The commit button: asks for a name first when there is none, then commits. */
  async commit(andPush = false): Promise<boolean> {
    if (!this.canCommit) return false;
    if (!(await this.git.identity().catch(() => null))) {
      this.identity = { name: "", email: "" };
      this.#pendingRetry = async () => void (await this.commit(andPush));
      return false;
    }
    this.findings = [];
    const ok = await this.#act("commit", async () => {
      const set = this.set;
      const paths = this.paths;
      if (paths.length > 0) {
        this.findings = await this.git.scan(paths);
        if (this.findings.length > 0) return;
      }
      const text = this.message;
      if (this.amend) await this.#amend(text, paths);
      else if (needsIndex(set)) await this.#commitIndex(set, text);
      else await this.git.commit(text, paths);
      const amended = this.amend;
      this.message = "";
      this.amend = false;
      this.#typed = "";
      this.result = amended ? "Amended the last commit." : commitMessage(Math.max(1, paths.length));
      if (andPush) {
        const status = await this.git.status();
        await this.git.push();
        this.result = `${commitMessage(Math.max(1, paths.length))} ${pushMessage(status)}`;
      }
    });
    await this.app.reload();
    return ok && this.findings.length === 0;
  }

  async #amend(text: string, paths: string[]): Promise<void> {
    const action = { action: "amend" as const, message: text, ...(paths.length > 0 ? { paths } : {}) };
    const plan = await this.git.plan(action);
    if (plan.blocked) throw new Error(plan.blocked.message);
    await this.git.apply(action);
  }

  /** Whole files and chosen lines go into the index, the index is committed. The index is its
   *  own undo: if the commit fails, what this call staged is taken out again. */
  async #commitIndex(set: CommitSet, text: string): Promise<void> {
    const staged: string[] = [];
    try {
      if (set.unstage.length > 0) await this.git.unstage(set.unstage.flatMap(pathsOf));
      for (const f of set.partial) {
        const d = await this.git.indexDiff(f.path, "unstaged");
        const chosen = chosenKeys(f, this.choice, d.diff);
        await this.git.stagePatch(toPatch(d, chosen));
        staged.push(f.path);
      }
      const whole = set.whole.flatMap(pathsOf);
      if (whole.length > 0) {
        await this.git.stage(whole);
        staged.push(...whole);
      }
      await this.git.commitStaged({ message: text });
    } catch (e) {
      if (staged.length > 0) await this.git.unstage(staged).catch(() => {});
      throw e;
    }
  }

  async saveIdentity(): Promise<void> {
    const who = this.identity;
    if (!who) return;
    try {
      await this.git.setIdentity({ name: who.name, email: who.email });
    } catch (e) {
      this.error = message(e);
      return;
    }
    this.identity = null;
    const retry = this.#pendingRetry;
    this.#pendingRetry = null;
    await retry?.();
  }

  async saveCredentials(): Promise<void> {
    const c = this.credentials;
    if (!c) return;
    try {
      await this.git.setCredentials(c.host, c.user, c.password);
    } catch (e) {
      this.error = message(e);
      return;
    }
    this.credentials = null;
    const retry = this.#pendingRetry;
    this.#pendingRetry = null;
    await retry?.();
  }

  cancelPrompts(): void {
    this.identity = null;
    this.credentials = null;
    this.#pendingRetry = null;
  }

  /** "Amend": loads the last commit's message (the typed one comes back when it is unticked). */
  async setAmend(on: boolean): Promise<void> {
    if (on === this.amend) return;
    if (on) {
      this.#typed = this.message;
      try {
        const last = await this.git.commitInfo("HEAD");
        this.message = last.message.replace(/\s+$/, "");
        this.amend = true;
        // The message is the next thing: ⌘/Ctrl+Enter then amends (two actions in all).
        queueMicrotask(() => document.querySelector<HTMLTextAreaElement>('textarea[data-testid="git-message"]')?.focus());
      } catch (e) {
        this.error = message(e);
      }
    } else {
      this.amend = false;
      this.message = this.#typed;
    }
  }

  async stage(f: GitWorkingFile, on: boolean): Promise<void> {
    await this.#act(on ? "stage" : "unstage", async () => {
      await (on ? this.git.stage(pathsOf(f)) : this.git.unstage(pathsOf(f)));
    });
    await this.app.reload();
  }

  /** Takes the file's changes out of the working tree; a copy is kept first (Undo brings it back). */
  async discard(f: GitWorkingFile): Promise<void> {
    const ok = await this.#act("discard", async () => {
      await this.git.apply({ action: "discard", paths: pathsOf(f).map(bare) });
      this.result = `Discarded ${bare(f.path)}. A copy is kept: Undo brings it back.`;
    });
    if (ok) await this.app.reload();
  }

  /** Parks everything (a stash with a plan and an undo). */
  async park(): Promise<void> {
    const ok = await this.#act("park", async () => {
      const r = await this.git.apply({ action: "stash" });
      this.result = r.message;
    });
    if (ok) await this.app.reload();
  }

  /** Whether the diff of `f` can show line boxes. */
  canPickLines(f: GitWorkingFile | null): boolean {
    return f !== null && lineChoosable(f) && this.diff.unstaged !== null && choosable(this.diff.unstaged.diff).length > 0;
  }
}

const states = new WeakMap<AppState, ChangesState>();

/** The one changes state of an app. */
export function changesFor(app: AppState): ChangesState {
  let s = states.get(app);
  if (!s) {
    // Made in a root of its own: its deriveds must outlive whichever component first asked for it.
    let made: ChangesState | undefined;
    $effect.root(() => {
      made = new ChangesState(app);
    });
    s = made!;
    states.set(app, s);
  }
  return s;
}

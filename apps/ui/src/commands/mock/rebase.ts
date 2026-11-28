// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `RebaseApi` (wave 3, strand A) on the kit's in-memory Git. It really rewrites the mock's
// history: new commit ids, the branch moves once at the end, the commits nothing refers to any
// more leave the graph (the real thing keeps them behind the backup ref), and the app's undo
// (`MockUndo`, which sees the changed fields) takes it back as one operation.
//
// How it differs from the real thing (`rpt_app::rebase`, `tk_git::rebase`):
// - A step replays a commit with a three-way merge of whole files (`mergeTrees` of the kit's mock,
//   plain text files: one side changed = taken, both sides changed = conflict). So the demo's
//   conflict is natural: reorder two commits that change the same file. There is no line merge.
// - Nothing is written while a rebase waits: the steps done so far live in memory (`Session`) and
//   the commits are made when the last step is through, so the whole rebase is one change of the
//   repository, whatever stops on the way. `abort` therefore changes nothing.
// - A conflict is "resolved" by `continue`: the commit takes its own side of the files that
//   collided. `edit` cannot change the commit; it stops and `continue` goes on. `skip` leaves the
//   stopped commit out.
// - The preview runs the rebase to its end (or its first stop), reads graph, refs and files, and
//   puts the repository back, like the mock dry run does.

import type { Core } from "@tailor-kit/git-ui/mock";
import { mergeTrees, type MockGit, type Tree } from "@tailor-kit/git-ui/mock";
import type { GitChangedFile, GitRefMove } from "@tailor-kit/git-ui/types";

import { autosquash, problem, type EditorRow } from "../../rebase/model";
import { BackendError, type RebaseApi } from "../backend";
import type {
  DryRun,
  Operation,
  OperationResult,
  RebaseOutcome,
  RebaseProgress,
  RebaseRequest,
  RebaseStep,
  RebaseStop,
  RebaseTodo,
  RebaseTodoItem,
} from "../types";

type Files = Tree<string>;

/** The fields of the kit mock's Git that make the repository's state (as `MockUndo` keeps them). */
const FIELDS = ["store", "branchesMap", "current", "detachedAt", "tagsMap", "tracking", "fetched", "remote", "own", "counter"] as const;

/** A commit made by the rebase, not yet written to the store. */
interface Made {
  tree: Files;
  message: string;
  author: string;
}

interface Stop {
  kind: RebaseStop;
  /** Index of the step that stopped. */
  at: number;
  conflicts?: string[];
  message?: string;
}

/** A rebase waiting for the user. */
interface Session {
  request: RebaseRequest;
  branch: string;
  origTip: string;
  onto: string;
  /** The last commit not replayed. */
  base: string;
  steps: RebaseStep[];
  /** The next step to run, or the one that stopped. */
  index: number;
  chain: Made[];
  stop: Stop | null;
}

const isProtectedName = (name: string) => name === "main" || name === "master" || name.startsWith("release/");
const short = (oid: string) => oid.slice(0, 7);
const clone = <T>(v: T): T => structuredClone(v);
const err = (kind: "invalid" | "git" | "not-found", message: string) => new BackendError(kind, message);

export class MockRebase implements RebaseApi {
  readonly #core: Core<string>;
  readonly #git: MockGit;
  #session: Session | null = null;
  #seq = 0;

  constructor(git: MockGit) {
    this.#git = git;
    this.#core = git as unknown as Core<string>;
  }

  // ---- reading ----

  #resolve(rev: string): string {
    try {
      return this.#core.resolveRev(rev);
    } catch {
      throw err("not-found", `There is no commit or branch "${rev}".`);
    }
  }

  /** Commits on a remote-tracking branch. */
  #remoteSet(): Set<string> {
    const out = new Set<string>();
    for (const oid of this.#core.fetched.values()) for (const a of this.#core.ancestors(oid)) out.add(a);
    return out;
  }

  /** The commits `tip` has that `base` has not, merges too, oldest first. */
  #range(tip: string, base: string): string[] {
    const have = this.#core.ancestors(base);
    return [...this.#core.ancestors(tip)]
      .filter((o) => !have.has(o))
      .sort((a, b) => this.#core.store.get(a)!.time - this.#core.store.get(b)!.time);
  }

  /** What a rebase replays: the same without merges (Git drops them unless told otherwise). */
  #replayed(tip: string, base: string): string[] {
    return this.#range(tip, base).filter((o) => this.#core.store.get(o)!.parents.length <= 1);
  }

  #branchOf(request: RebaseRequest): { branch: string; tip: string } {
    const branch = request.branch ?? this.#core.current;
    if (!branch) throw err("invalid", "You are not on a branch. Switch to one, or name the branch to rebase.");
    const tip = this.#core.branchesMap.get(branch);
    if (!tip) throw err("not-found", `There is no branch "${branch}".`);
    return { branch, tip };
  }

  /** What a request replays: branch, tip, onto, base and the resolved steps, oldest first. */
  #setup(request: RebaseRequest): { branch: string; tip: string; onto: string; base: string; steps: RebaseStep[] } {
    const { branch, tip } = this.#branchOf(request);
    const onto = this.#resolve(request.onto);
    const base = request.upstream ? this.#resolve(request.upstream) : this.#core.baseOf(tip, onto);
    if (!base) throw err("git", `${branch} and ${request.onto} have no history in common.`);
    const ids = this.#replayed(tip, base);
    let steps: RebaseStep[];
    if (request.steps?.length) {
      steps = request.steps.map((s) => ({ ...s, commit: this.#resolve(s.commit) }));
    } else if (request.autosquash) {
      steps = autosquash(ids.map((commit) => ({ commit, subject: this.#subject(commit) }))).map((l) => ({ kind: l.kind, commit: l.commit }));
    } else {
      steps = ids.map((commit) => ({ kind: "pick" as const, commit }));
    }
    return { branch, tip, onto, base, steps };
  }

  #subject(oid: string): string {
    return this.#core.store.get(oid)!.message.split("\n")[0] ?? "";
  }

  async todo(request: RebaseRequest): Promise<RebaseTodo> {
    const { branch, onto, base, steps } = this.#setup(request);
    if (steps.length === 0) throw err("invalid", "There is nothing to rebase.");
    const remote = this.#remoteSet();
    const folds = new Map<string, string>();
    const all = this.#replayed(this.#branchOf(request).tip, base);
    for (const l of autosquash(all.map((commit) => ({ commit, subject: this.#subject(commit) })))) if (l.into) folds.set(l.commit, l.into);
    const items: RebaseTodoItem[] = steps.map((step) => {
      const c = this.#core.store.get(step.commit)!;
      return {
        step,
        subject: c.message.split("\n")[0] ?? "",
        author: c.author,
        time: c.time,
        ...(folds.has(step.commit) ? { fixup_of: folds.get(step.commit)! } : {}),
        published: remote.has(step.commit),
      };
    });
    const guarded = isProtectedName(branch) && items.some((i) => i.published);
    return {
      branch,
      onto,
      base,
      items,
      ...(guarded ? { protected: `${branch} is a protected branch: its commits on the remote cannot be rewritten.` } : {}),
    };
  }

  async progress(): Promise<RebaseProgress | null> {
    return this.#session ? this.#progress(this.#session) : null;
  }

  #progress(s: Session): RebaseProgress {
    const stop = s.stop!;
    return {
      branch: s.branch,
      onto: s.onto,
      orig_head: s.origTip,
      done: s.steps.slice(0, stop.at).map((x) => ({ ...x })),
      todo: s.steps.slice(stop.at + 1).map((x) => ({ ...x })),
      stopped_at: s.steps[stop.at]!.commit,
      stop: stop.kind,
      ...(stop.conflicts ? { conflicts: [...stop.conflicts] } : {}),
      ...(stop.message !== undefined ? { message: stop.message } : {}),
    };
  }

  // ---- the engine ----

  /** The three-way merge of replaying `oid` on `tip`: the new tree and the files that collide. */
  #replay(oid: string, tip: Files): { tree: Files; conflicts: string[] } {
    const c = this.#core.store.get(oid)!;
    const parent = c.parents[0] ? this.#core.store.get(c.parents[0])!.tree : new Map<string, string>();
    const tree = clone(tip);
    const conflicts: string[] = [];
    for (const m of mergeTrees(this.#core.content, parent, tip, c.tree)) {
      if (m.conflicts.length > 0) conflicts.push(`/${m.path}`);
      else if (m.merged === undefined) tree.delete(m.path);
      else tree.set(m.path, clone(m.merged));
    }
    return { tree, conflicts };
  }

  /** The commit's own side of the files that collided (what the user decided in the mock). */
  #resolved(oid: string, tip: Files, paths: string[]): Files {
    const own = this.#core.store.get(oid)!.tree;
    const tree = this.#replay(oid, tip).tree;
    for (const p of paths) {
      const file = p.replace(/^\//, "");
      const mine = own.get(file);
      if (mine === undefined) tree.delete(file);
      else tree.set(file, clone(mine));
    }
    return tree;
  }

  #tipTree(s: Session): Files {
    return s.chain.at(-1)?.tree ?? clone(this.#core.store.get(s.onto)!.tree);
  }

  /** Puts the step's result on the chain. `kind` is the step's, or `pick` for a resolved conflict. */
  #apply(s: Session, step: RebaseStep, tree: Files, kind = step.kind): void {
    const c = this.#core.store.get(step.commit)!;
    const prev = s.chain.at(-1);
    if (kind === "squash" || kind === "fixup") {
      if (!prev) throw err("git", "The first commit cannot be squashed or fixed up: there is no commit before it to melt into.");
      prev.tree = tree;
      if (kind === "squash") prev.message = step.message ?? `${prev.message}\n\n${c.message}`;
      return;
    }
    // A commit that changes nothing on the new base is left out, as Git does.
    if (kind === "pick" && prev && this.#same(prev.tree, tree)) return;
    if (kind === "pick" && !prev && this.#same(clone(this.#core.store.get(s.onto)!.tree), tree)) return;
    s.chain.push({ tree, message: kind === "reword" ? (step.message ?? c.message) : c.message, author: c.author });
  }

  #same(a: Files, b: Files): boolean {
    return [...new Set([...a.keys(), ...b.keys()])].every((p) => this.#core.content.identical(a.get(p), b.get(p)));
  }

  /** Runs steps until one stops or all are through. */
  #advance(s: Session): void {
    while (s.index < s.steps.length) {
      const step = s.steps[s.index]!;
      if (step.kind === "drop") {
        s.index++;
        continue;
      }
      const { tree, conflicts } = this.#replay(step.commit, this.#tipTree(s));
      if (conflicts.length > 0) {
        s.stop = { kind: "conflict", at: s.index, conflicts };
        return;
      }
      this.#apply(s, step, tree);
      if (step.kind === "edit") {
        s.stop = { kind: "edit", at: s.index };
        return;
      }
      if (step.kind === "reword" && !step.message) {
        s.stop = { kind: "message", at: s.index, message: this.#core.store.get(step.commit)!.message };
        return;
      }
      s.index++;
    }
    s.stop = null;
  }

  #begin(request: RebaseRequest): Session {
    if (this.#session) throw err("invalid", "A rebase is already in progress. Continue it, skip the commit or abort it first.");
    const { branch, tip, onto, base, steps } = this.#setup(request);
    if (steps.length === 0) throw err("invalid", "There is nothing to rebase.");
    const wrong = problem(steps.map((step): EditorRow => ({ item: { step, subject: "", author: "", time: 0, published: false }, kind: step.kind, message: "" })));
    if (wrong) throw err("git", wrong);
    const remote = this.#remoteSet();
    const shared = steps.filter((x) => remote.has(x.commit)).length;
    if (shared > 0 && isProtectedName(branch)) {
      throw err("git", `${branch} is a protected branch: its commits on the remote cannot be rewritten.`);
    }
    if (shared > 0 && !request.allow_published) {
      throw err("git", `${shared === 1 ? "A commit is" : `${shared} commits are`} on a remote. Confirm that you want to replace ${shared === 1 ? "it" : "them"}.`);
    }
    return { request, branch, origTip: tip, onto, base, steps, index: 0, chain: [], stop: null };
  }

  /** Writes the commits and moves the branch: the only place the repository changes. The commits it
   *  replaced leave the store unless `prune` is false (the preview reads from them first). */
  #finish(s: Session, prune = true): string {
    const c = this.#core;
    let parent = s.onto;
    for (const m of s.chain) parent = c.newCommit([parent], m.tree, m.message, m.author);
    const before = c.store.get(s.origTip)!.tree;
    const after = c.store.get(parent)!.tree;
    if (c.current === s.branch) {
      const touched = [...new Set([...before.keys(), ...after.keys()])].filter((p) => !c.content.identical(before.get(p), after.get(p)));
      const dirty = c.files().filter((f) => touched.includes(f.path.replace(/^\//, "")));
      if (dirty.length > 0) throw err("git", `Commit your changes to ${dirty.map((f) => f.path).join(", ")} before you rebase.`);
      c.moveWork(before, after);
    }
    c.branchesMap.set(s.branch, parent);
    if (prune) this.#prune(this.#range(s.origTip, s.base));
    return parent;
  }

  /** The commits the rebase replaced leave the store when no ref reaches them. */
  #prune(candidates: string[]): void {
    const c = this.#core;
    const keep = new Set<string>();
    const roots = [
      ...[...c.branchesMap.values()].filter((o): o is string => o !== null),
      ...c.fetched.values(),
      ...[...c.tagsMap.values()].map((t) => t.oid),
      ...c.stashList.map((x) => x.oid),
      ...(c.detachedAt ? [c.detachedAt] : []),
      ...(c.mergeHead ? [c.mergeHead] : []),
    ];
    for (const r of roots) for (const a of c.ancestors(r)) keep.add(a);
    for (const o of candidates) if (!keep.has(o)) c.store.delete(o);
  }

  // ---- writing ----

  #operation(summary: string, refs: GitRefMove[]): Operation {
    const n = ++this.#seq;
    const time = Math.floor(Date.now() / 1000);
    return {
      id: `rebase-${time}-${n}`,
      action: "rebase",
      summary,
      time,
      source: "app",
      worktree: "main",
      refs,
      undoable: true,
      interrupted: false,
    };
  }

  #result(message: string, refs: GitRefMove[]): OperationResult {
    return { message, operation: this.#operation(message, refs), reload: true };
  }

  /** Runs the session; when it ends, writes it and answers; when it stops, answers with the stop. */
  #run(s: Session, onto: string): RebaseOutcome {
    const waiting = this.#session === s;
    this.#advance(s);
    if (s.stop) {
      this.#session = s;
      const word = s.stop.kind === "conflict" ? "a conflict" : s.stop.kind === "edit" ? "an edit" : "a message";
      return {
        result: { message: `Rebase stopped at ${this.#subject(s.steps[s.stop.at]!.commit)}: waiting for ${word}.`, operation: this.#operation("Rebase stopped", []), reload: true },
        stopped: this.#progress(s),
      };
    }
    let after: string;
    try {
      after = this.#finish(s);
    } catch (e) {
      // A rebase that was waiting stays waiting, so it can still be aborted.
      if (waiting) {
        s.stop = { kind: "other", at: Math.max(0, s.steps.length - 1), message: e instanceof Error ? e.message : String(e) };
        this.#session = s;
      }
      throw e;
    }
    this.#session = null;
    const refs: GitRefMove[] = [{ name: `refs/heads/${s.branch}`, before: s.origTip, after }];
    const n = s.chain.length;
    return { result: this.#result(`Rebased ${s.branch} onto ${onto}: ${n} ${n === 1 ? "commit" : "commits"}.`, refs) };
  }

  async start(request: RebaseRequest): Promise<RebaseOutcome> {
    const s = this.#begin(request);
    return this.#run(s, request.onto);
  }

  #waiting(): Session {
    if (!this.#session) throw err("invalid", "There is no rebase in progress.");
    return this.#session;
  }

  async continue(message?: string): Promise<RebaseOutcome> {
    const s = this.#waiting();
    const stop = s.stop!;
    const step = s.steps[stop.at]!;
    const text = message?.trim() ? message : undefined;
    if (stop.kind === "other") throw err("git", stop.message ?? "This rebase cannot go on here. Abort it.");
    if (stop.kind === "conflict") {
      const tree = this.#resolved(step.commit, this.#tipTree(s), stop.conflicts ?? []);
      const kind = step.kind === "squash" || step.kind === "fixup" ? step.kind : step.kind === "reword" && step.message ? "reword" : "pick";
      this.#apply(s, step, tree, kind);
      if (text && kind !== "squash" && kind !== "fixup") s.chain.at(-1)!.message = text;
    } else if (stop.kind === "message" && text) {
      s.chain.at(-1)!.message = text;
    }
    s.index = stop.at + 1;
    s.stop = null;
    return this.#run(s, s.request.onto);
  }

  async skip(): Promise<RebaseOutcome> {
    const s = this.#waiting();
    const stop = s.stop!;
    // Skipping an edit or a reword that already took its place leaves that commit out.
    if (stop.kind === "edit" || stop.kind === "message") s.chain.pop();
    s.index = stop.at + 1;
    s.stop = null;
    return this.#run(s, s.request.onto);
  }

  async abort(): Promise<OperationResult> {
    const s = this.#waiting();
    this.#session = null;
    // Nothing was written while it waited, so the branch is where it was.
    return this.#result(`Rebase of ${s.branch} aborted; it is as it was.`, []);
  }

  async pull(): Promise<RebaseOutcome> {
    const c = this.#core;
    const branch = c.current;
    if (!branch) throw err("invalid", "You are not on a branch.");
    if (c.remote) for (const [k, v] of c.remote) c.fetched.set(k, v);
    const up = c.fetched.get(branch);
    const tip = c.branchesMap.get(branch);
    if (!up || !tip) throw err("git", `${branch} has no upstream branch to pull from.`);
    if (c.ancestors(tip).has(up)) return { result: this.#result("Already up to date.", []) };
    if (c.ancestors(up).has(tip)) {
      c.moveWork(c.store.get(tip)!.tree, c.store.get(up)!.tree);
      c.branchesMap.set(branch, up);
      return { result: this.#result(`Moved ${branch} forward to ${short(up)}.`, [{ name: `refs/heads/${branch}`, before: tip, after: up }]) };
    }
    return this.start({ branch, onto: `origin/${branch}`, allow_published: true });
  }

  // ---- the dry run ----

  #capture(): Record<string, unknown> {
    const core = this.#core as unknown as Record<string, unknown>;
    return Object.fromEntries(FIELDS.map((f) => [f, structuredClone(core[f])]));
  }

  #restore(state: Record<string, unknown>): void {
    const core = this.#core as unknown as Record<string, unknown>;
    for (const f of FIELDS) core[f] = structuredClone(state[f]);
  }

  async preview(request: RebaseRequest): Promise<DryRun> {
    const saved = this.#capture();
    const c = this.#core;
    const hadSession = this.#session;
    try {
      const s = this.#begin(request);
      const before = new Map<string, string | null>([...c.branchesMap].map(([k, v]) => [`refs/heads/${k}`, v]));
      if (c.current) before.set("HEAD", c.branchesMap.get(c.current) ?? null);
      this.#advance(s);
      const conflicts = s.stop?.conflicts ?? [];
      const n = s.chain.length;
      // A stop shows what is done so far; the dry run says where it would stop.
      const summary = s.stop
        ? `Rebase of ${s.branch} would stop at ${this.#subject(s.steps[s.stop.at]!.commit)}${s.stop.kind === "conflict" ? " with a conflict" : ""}.`
        : `Rebase ${s.branch} onto ${request.onto}: ${n} ${n === 1 ? "commit" : "commits"} replayed.`;
      const tip = this.#finish(s, false);
      const files: GitChangedFile[] = tip !== s.origTip ? await this.#git.changes(s.origTip, tip).catch(() => []) : [];
      const old = this.#replayed(s.origTip, s.base);
      this.#prune(this.#range(s.origTip, s.base));
      const after = new Map<string, string | null>([...c.branchesMap].map(([k, v]) => [`refs/heads/${k}`, v]));
      if (c.current) after.set("HEAD", c.branchesMap.get(c.current) ?? null);
      const refs = [...new Set([...before.keys(), ...after.keys()])]
        .map((name) => ({ name, before: before.get(name) ?? null, after: after.get(name) ?? null }))
        .filter((m) => m.before !== m.after);
      const graph = await this.#git.graph({ skip: 0, limit: 50 });
      const shown = new Set(graph.commits.map((x) => x.oid));
      const left = old.filter((o) => !shown.has(o));
      return {
        id: `rebase-dry-${++this.#seq}`,
        summary,
        refs,
        graph,
        files,
        ...(conflicts.length ? { conflicts } : {}),
        ...(left.length ? { left_behind: left } : {}),
        exact: conflicts.length === 0,
      };
    } finally {
      this.#restore(saved);
      this.#session = hadSession;
    }
  }
}

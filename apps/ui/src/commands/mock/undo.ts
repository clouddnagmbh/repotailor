// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `UndoApi` (wave 2, strand B), with the rules of `rpt_app::undo`: every change of the
// mock's Git is one operation with the state before it (the snapshot); `state` offers the newest
// operation in effect and the newest undo for redo; undo and redo are operations themselves; a
// stale one (the repository changed since) is refused in plain words and changes nothing.
//
// The mock sees an operation when it is asked for the state: whatever changed since it last
// looked is one operation, named after the kit mock's newest journal entry when there is a new
// one. What it keeps of a state is what the kit mock's Git holds in its open fields (refs, HEAD,
// the working files (`own`), the merge in progress, the stash list); the mock's index lives inside the
// kit and is not part of it.

import type { MockGit } from "@tailor-kit/git-ui/mock";

import { BackendError, type UndoApi } from "../backend";
import type { Operation, OperationResult, UndoState } from "../types";

/** The open fields of the kit mock's Git (its `Core`) that make the repository's state. */
const FIELDS = [
  "store",
  "branchesMap",
  "current",
  "detachedAt",
  "tagsMap",
  "tracking",
  "fetched",
  "remote",
  "remoteUrls",
  "remoteTags",
  "mergeHead",
  "mergeKind",
  "mergeBaseOid",
  "mergeMessage",
  "conflicts",
  "stashList",
  "own",
] as const;

type State = Record<(typeof FIELDS)[number], unknown>;

interface Entry {
  op: Operation;
  before: State;
  after: State;
}

/** A stable text of a state, to compare two (Maps and Sets in insertion order, as the mock keeps them). */
function text(s: State): string {
  return JSON.stringify(s, (_k, v: unknown) => {
    if (v instanceof Map) return { map: [...v.entries()] };
    if (v instanceof Set) return { set: [...v.values()] };
    return v;
  });
}

export class MockUndo implements UndoApi {
  readonly #git: MockGit;
  readonly #core: Record<string, unknown>;
  /** Oldest first. */
  readonly #log: Entry[] = [];
  /** The state when the mock last looked (`null`: it has not yet; the first look is the start,
   *  so whatever a harness sets up before is no operation). */
  #seen: State | null = null;
  #seenText = "";
  #journalTop: string | null = null;
  /** The tip of the branch when the mock last looked (to name a commit the journal lacks). */
  #tip: string | null = null;
  #seq = 0;

  constructor(git: MockGit) {
    this.#git = git;
    this.#core = git as unknown as Record<string, unknown>;
  }

  /** A change made outside RepoTailor (`git` on the command line): no operation, so what was
   *  done before it is stale now. */
  async outside(change: () => void): Promise<void> {
    await this.#observe();
    change();
    if (this.#seen === null) return;
    this.#seen = this.#capture();
    this.#seenText = text(this.#seen);
    this.#journalTop = (await this.#git.lastAction().catch(() => null))?.id ?? null;
  }

  /** The operations so far, oldest first (for tests). */
  get operations(): Operation[] {
    return this.#log.map((e) => ({ ...e.op }));
  }

  #capture(): State {
    const s = {} as State;
    for (const f of FIELDS) s[f] = structuredClone(this.#core[f]);
    return s;
  }

  #restore(s: State): void {
    for (const f of FIELDS) this.#core[f] = structuredClone(s[f]);
  }

  #operation(action: string, summary: string, undoes?: string): Operation {
    const n = ++this.#seq;
    const time = Math.floor(Date.now() / 1000);
    const op: Operation = {
      id: `${time}-${n}`,
      action,
      summary,
      time,
      source: "app",
      worktree: "main",
      refs: [],
      snapshot: `refs/repotailor/snapshots/main/${time}-${n}`,
      undoable: true,
      interrupted: false,
    };
    if (undoes) op.undoes = undoes;
    return op;
  }

  /** One look at a time: two overlapping looks would both see the same change. */
  #looking: Promise<void> = Promise.resolve();

  /** Whatever changed since the mock last looked becomes one operation. */
  #observe(): Promise<void> {
    const look = this.#looking.then(() => this.#look());
    this.#looking = look.catch(() => undefined);
    return look;
  }

  async #look(): Promise<void> {
    const now = this.#capture();
    const nowText = text(now);
    if (this.#seen === null) {
      this.#journalTop = (await this.#git.lastAction().catch(() => null))?.id ?? null;
      this.#tip = (await this.#git.log(1).then((l) => l[0]?.oid ?? null).catch(() => null)) ?? null;
      this.#seen = now;
      this.#seenText = nowText;
      return;
    }
    if (nowText === this.#seenText) return;
    const last = await this.#git.lastAction().catch(() => null);
    const fresh = last && last.id !== this.#journalTop ? last : null;
    this.#journalTop = last?.id ?? null;
    let action = fresh?.action ?? "change";
    let summary = fresh?.summary ?? "Changed the repository.";
    if (!fresh) {
      // The kit mock journals only some actions; a new tip of the branch is still a commit.
      const tip = await this.#git.log(1).then((l) => l[0] ?? null).catch(() => null);
      if (tip && tip.oid !== this.#tip && this.#tip !== null) {
        action = "commit";
        summary = `Committed “${tip.summary}” on ${String(this.#core["current"] ?? "the branch")}.`;
      }
    }
    this.#tip = (await this.#git.log(1).then((l) => l[0]?.oid ?? null).catch(() => null)) ?? this.#tip;
    const op = this.#operation(action, summary);
    this.#log.push({ op, before: this.#seen, after: now });
    this.#seen = now;
    this.#seenText = nowText;
  }

  /** Operations in effect, newest first (an undo cancels what it took back; a redo the undo). */
  #inEffect(): Entry[] {
    const cancelled = new Set<string>();
    const out: Entry[] = [];
    for (const e of [...this.#log].reverse()) {
      if (cancelled.has(e.op.id)) continue;
      if (e.op.undoes) cancelled.add(e.op.undoes);
      out.push(e);
    }
    return out;
  }

  #stale(e: Entry): string | undefined {
    return text(e.after) === this.#seenText ? undefined : "The repository changed since, so undoing would lose newer work.";
  }

  #offer(e: Entry | undefined): Operation | undefined {
    if (!e) return undefined;
    const stale = this.#stale(e);
    return stale ? { ...e.op, stale } : { ...e.op };
  }

  async state(): Promise<UndoState> {
    await this.#observe();
    const active = this.#inEffect();
    const head = active.find((e) => e.op.action !== "redo");
    const out: UndoState = {};
    const undo = this.#offer(active.find((e) => e.op.action !== "undo"));
    const redo = this.#offer(head?.op.action === "undo" ? head : undefined);
    if (undo) out.undo = undo;
    if (redo) out.redo = redo;
    return out;
  }

  async #takeBack(id: string, redo: boolean): Promise<OperationResult> {
    await this.#observe();
    const verb = redo ? "redo" : "undo";
    const e = this.#log.find((x) => x.op.id === id);
    if (!e) throw new BackendError("not-found", `There is no operation ${id}.`);
    if (redo && e.op.action !== "undo") throw new BackendError("invalid", "Only an undo can be redone.");
    const stale = this.#stale(e);
    if (stale) throw new BackendError("git", `Cannot ${verb}: ${stale}`);
    const summary = `${redo ? "Redid" : "Undid"}: ${e.op.summary.replace(/^(Undid|Redid): /, "")}`;
    this.#restore(e.before);
    const op = this.#operation(verb, summary, e.op.id);
    const now = this.#capture();
    this.#log.push({ op, before: e.after, after: now });
    this.#seen = now;
    this.#seenText = text(now);
    return { message: summary, operation: op, reload: true };
  }

  undo(id: string): Promise<OperationResult> {
    return this.#takeBack(id, false);
  }

  redo(id: string): Promise<OperationResult> {
    return this.#takeBack(id, true);
  }
}

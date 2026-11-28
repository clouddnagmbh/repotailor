// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The interactive rebase editor's logic (wave 3, strand A), without any view: the rows, moving
// them, setting what each does, the request the editor sends, and the order `git rebase
// --autosquash` makes. The mock backend uses the same autosquash, so editor and mock agree.

import type { RebaseRequest, RebaseStep, RebaseStepKind, RebaseTodo, RebaseTodoItem } from "../commands/types";

export const KINDS: readonly RebaseStepKind[] = ["pick", "reword", "edit", "squash", "fixup", "drop"];

/** The single keys that set the kind of the focused row, as in `git rebase -i`. */
export const KIND_KEYS: Readonly<Record<string, RebaseStepKind>> = {
  p: "pick",
  r: "reword",
  e: "edit",
  s: "squash",
  f: "fixup",
  d: "drop",
};

export const KIND_LABEL: Readonly<Record<RebaseStepKind, string>> = {
  pick: "Pick",
  reword: "Reword",
  edit: "Edit",
  squash: "Squash",
  fixup: "Fixup",
  drop: "Drop",
};

export const KIND_HELP: Readonly<Record<RebaseStepKind, string>> = {
  pick: "Keep the commit as it is",
  reword: "Keep it, change the message",
  edit: "Stop here so you can change it",
  squash: "Melt into the commit before, join the messages",
  fixup: "Melt into the commit before, keep that message",
  drop: "Remove the commit",
};

/** One line of the editor: the commit as the todo gave it, and what the user made of it. */
export interface EditorRow {
  item: RebaseTodoItem;
  kind: RebaseStepKind;
  /** The new message of `reword`; the message of the melted commit for `squash` (empty: both joined). */
  message: string;
}

/** The commit id of a row. */
export const commitOf = (row: EditorRow): string => row.item.step.commit;

export function rowsFrom(todo: RebaseTodo): EditorRow[] {
  return todo.items.map((item) => ({ item, kind: item.step.kind, message: item.step.message ?? "" }));
}

/** Moves the row at `from` so that it ends up at index `to` (both clamped); a new array. */
export function moveRow(rows: readonly EditorRow[], from: number, to: number): EditorRow[] {
  const out = [...rows];
  if (from < 0 || from >= out.length) return out;
  const target = Math.min(Math.max(to, 0), out.length - 1);
  const [row] = out.splice(from, 1);
  out.splice(target, 0, row!);
  return out;
}

/** Moves the row at `index` one place up (`-1`, earlier in the todo) or down (`1`). */
export const moveBy = (rows: readonly EditorRow[], index: number, delta: number): EditorRow[] => moveRow(rows, index, index + delta);

/** Sets the kind of the row at `index`. A reword starts from the commit's subject. */
export function setKind(rows: readonly EditorRow[], index: number, kind: RebaseStepKind): EditorRow[] {
  return rows.map((row, i) => {
    if (i !== index) return row;
    const message = kind === "reword" && row.message.trim() === "" ? row.item.subject : row.message;
    return { ...row, kind, message };
  });
}

export function setMessage(rows: readonly EditorRow[], index: number, message: string): EditorRow[] {
  return rows.map((row, i) => (i === index ? { ...row, message } : row));
}

/** Kinds that take a message from the editor. */
export const takesMessage = (kind: RebaseStepKind): boolean => kind === "reword" || kind === "squash";

/** Squash and fixup melt a commit into the one before it. */
export const folds = (kind: RebaseStepKind): boolean => kind === "squash" || kind === "fixup";

/** What stops the rebase from starting, in plain words; `null`: nothing. */
export function problem(rows: readonly EditorRow[]): string | null {
  if (rows.length === 0) return "There is nothing to rebase.";
  const first = rows.find((r) => r.kind !== "drop");
  if (!first) return "Every commit is dropped; there is nothing left to rebase.";
  if (folds(first.kind)) return "The first commit cannot be squashed or fixed up: there is no commit before it to melt into.";
  return null;
}

/** Whether the editor's list differs from what the todo gave (order, kind or message). */
export function changed(todo: RebaseTodo, rows: readonly EditorRow[]): boolean {
  if (rows.length !== todo.items.length) return true;
  return rows.some((row, i) => {
    const item = todo.items[i]!;
    return commitOf(row) !== item.step.commit || row.kind !== item.step.kind || (takesMessage(row.kind) && row.message !== (item.step.message ?? ""));
  });
}

/** How many commits of the list are on a remote: replacing them rewrites shared history and is asked to be confirmed. */
export const publishedCount = (rows: readonly EditorRow[]): number => rows.filter((r) => r.item.published).length;

export function stepOf(row: EditorRow): RebaseStep {
  const text = row.message.trim();
  const step: RebaseStep = { kind: row.kind, commit: commitOf(row) };
  // A reword without a message stops the rebase and asks for it (the progress banner).
  if (takesMessage(row.kind) && text !== "") step.message = row.message.replace(/\s+$/, "");
  return step;
}

export interface BuildOptions {
  autosquash: boolean;
  allowPublished: boolean;
}

/** The request the editor sends: the one it was opened with, plus the todo as the list shows it. */
export function buildRequest(base: RebaseRequest, rows: readonly EditorRow[], options: BuildOptions): RebaseRequest {
  const request: RebaseRequest = { ...base, steps: rows.map(stepOf), autosquash: options.autosquash };
  if (options.allowPublished) request.allow_published = true;
  else delete request.allow_published;
  return request;
}

// ---- Autosquash ----

const PREFIXES = ["fixup! ", "squash! ", "amend! "] as const;

/** The subject a `fixup!`/`squash!`/`amend!` commit names (any number of prefixes), or `null`. */
export function fixupTarget(subject: string): string | null {
  let s = subject;
  let found = false;
  for (let again = true; again; ) {
    again = false;
    for (const p of PREFIXES) {
      if (s.startsWith(p)) {
        s = s.slice(p.length);
        found = true;
        again = true;
      }
    }
  }
  return found ? s : null;
}

export interface AutosquashInput {
  commit: string;
  subject: string;
}

export interface AutosquashLine {
  commit: string;
  kind: RebaseStepKind;
  /** The commit it melts into (the root of its group), for `fixup` and `squash`. */
  into?: string;
}

/**
 * Git's `--autosquash` on a todo (oldest first): every `fixup!`/`squash!`/`amend!` commit moves
 * behind the commit it names (by subject, by the start of a subject, or by commit id) and becomes
 * `fixup` or `squash` (`amend!` keeps the fixup's message in Git; here it is a fixup too). One
 * naming nothing earlier in the list stays a pick, where it is.
 */
export function autosquash(commits: readonly AutosquashInput[]): AutosquashLine[] {
  const root: (number | null)[] = commits.map(() => null);
  commits.forEach((c, i) => {
    const wanted = fixupTarget(c.subject);
    if (wanted === null) return;
    // The nearest earlier commit that is named: exact subject first, then by the start of a subject or an id.
    let hit = -1;
    for (let j = i - 1; j >= 0 && hit < 0; j--) if (commits[j]!.subject === wanted || commits[j]!.commit === wanted) hit = j;
    for (let j = i - 1; j >= 0 && hit < 0; j--) {
      const s = commits[j]!.subject;
      if (s.startsWith(wanted) || (wanted.length >= 7 && commits[j]!.commit.startsWith(wanted))) hit = j;
    }
    if (hit < 0) return;
    // A fixup of a fixup melts into the same commit.
    root[i] = root[hit] ?? hit;
  });
  const out: AutosquashLine[] = [];
  commits.forEach((c, i) => {
    if (root[i] !== null) return;
    out.push({ commit: c.commit, kind: "pick" });
    commits.forEach((f, k) => {
      if (root[k] !== i) return;
      const squash = f.subject.startsWith("squash! ");
      out.push({ commit: f.commit, kind: squash ? "squash" : "fixup", into: c.commit });
    });
  });
  return out;
}

/** The commit that `row` would melt into with autosquash, if it is a `fixup!`/`squash!` one. */
export const foldsInto = (row: EditorRow): string | undefined => row.item.fixup_of;

/** `git rebase -i <commit>^`: the request for the commits from `commit` to the tip of the current branch. */
export const fromCommit = (commit: string): RebaseRequest => ({ onto: `${commit}^`, upstream: `${commit}^` });

/** Where moving `commit` to `above`/`below` the row of `target` puts it in the todo (oldest first, so
 *  the graph's "above" = newer = later). `null`: no change. */
export function reorderForDrop(order: readonly string[], commit: string, target: string, position: "above" | "below"): string[] | null {
  const from = order.indexOf(commit);
  const at = order.indexOf(target);
  if (from < 0 || at < 0 || from === at) return null;
  const without = order.filter((c) => c !== commit);
  const t = without.indexOf(target);
  const next = [...without.slice(0, position === "above" ? t + 1 : t), commit, ...without.slice(position === "above" ? t + 1 : t)];
  return next.every((c, i) => c === order[i]) ? null : next;
}

/** Puts `rows` in the order of `order` (commit ids); rows not named keep their relative place at the end. */
export function arrange(rows: readonly EditorRow[], order: readonly string[]): EditorRow[] {
  const rank = new Map(order.map((c, i) => [c, i]));
  return [...rows].sort((a, b) => (rank.get(commitOf(a)) ?? order.length) - (rank.get(commitOf(b)) ?? order.length));
}

export function summary(rows: readonly EditorRow[]): string {
  const n = (k: RebaseStepKind) => rows.filter((r) => r.kind === k).length;
  const parts = KINDS.filter((k) => k !== "pick" && n(k) > 0).map((k) => `${n(k)} ${KIND_LABEL[k].toLowerCase()}`);
  const kept = rows.length - n("drop");
  return `${kept} ${kept === 1 ? "commit" : "commits"} replayed${parts.length ? `: ${parts.join(", ")}` : ""}`;
}

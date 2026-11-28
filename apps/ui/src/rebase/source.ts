// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Sources of rebase plans (wave 5): an add-on hands the editor a proposal for the todo. The
// editor offers one "Suggest: <title>" button per source; a proposal replaces the rows of the
// editor only, nothing runs without "Start rebase". This file is the contract and the check
// that keeps a proposal honest: it may reorder and re-label the commits of the todo, never add,
// repeat or lose one.

import type { RebaseRequest, RebaseStepKind, RebaseTodo } from "../commands/types";
import { KINDS, commitOf, type EditorRow } from "./model";

export interface RebasePlanProposal {
  todo: RebaseTodo;
  /** Short explanations shown with the proposal. */
  notes: string[];
}

export interface RebasePlanSource {
  /** Unique among the sources. */
  id: string;
  /** The button reads "Suggest: <title>". */
  title: string;
  propose(request: RebaseRequest, todo: RebaseTodo): Promise<RebasePlanProposal>;
}

export type Applied = { rows: EditorRow[]; notes: string[] } | { error: string };

const short = (commit: string) => commit.slice(0, 7);

/** The rows a proposal makes of the editor's rows, or why it is refused. The rows keep the
 *  commit data the editor already read (a source cannot change what a commit is); only the
 *  order, the kind and the message come from the proposal. */
export function applyProposal(current: readonly EditorRow[], proposal: RebasePlanProposal): Applied {
  const known = new Map(current.map((r) => [commitOf(r), r]));
  const seen = new Set<string>();
  const rows: EditorRow[] = [];
  for (const item of proposal.todo.items) {
    const commit = item.step.commit;
    const base = known.get(commit);
    if (!base) return { error: `The proposal names a commit that is not in this rebase (${short(commit)}); it was not applied.` };
    if (seen.has(commit)) return { error: `The proposal lists the commit ${short(commit)} twice; it was not applied.` };
    if (!(KINDS as readonly string[]).includes(item.step.kind as RebaseStepKind)) {
      return { error: `The proposal gives ${short(commit)} an unknown action (${String(item.step.kind)}); it was not applied.` };
    }
    seen.add(commit);
    rows.push({ item: base.item, kind: item.step.kind, message: item.step.message ?? "" });
  }
  const left = current.filter((r) => !seen.has(commitOf(r)));
  if (left.length > 0) {
    return { error: `The proposal leaves out ${left.length === 1 ? "a commit" : `${left.length} commits`} (${left.map((r) => short(commitOf(r))).join(", ")}); drop commits explicitly. It was not applied.` };
  }
  return { rows, notes: proposal.notes };
}

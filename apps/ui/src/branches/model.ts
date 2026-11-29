// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The rows of the branch switcher (⌘B) and how typing filters them (docs/wellen/welle-8.md,
// section 5). Pure functions, no DOM: the list is filtered in the window on every key press
// (budget `branch_switcher`: under 16 ms at 5 000 refs), so the work per key is one scan with
// strings that were lower-cased once, and only the first `LIMIT` rows reach the screen.
//
// Order without input is the order `branches_list` answers (previous branch, the ten most
// recently used, local by last commit, remote). With input the best match first; ties keep that
// order, so the previous branch still wins an equal match.

import type { BranchOverview } from "../commands/types";

/** Branches whose newest commit is older than this are marked "stale". */
export const STALE_DAYS = 30;
/** Rows drawn at most; the rest is "N more": keep typing. */
export const LIMIT = 30;

export type RowKind = "local" | "remote" | "tag" | "create";

export interface SwitcherRow {
  /** Unique in the list. */
  key: string;
  kind: RowKind;
  /** The name shown; for a remote branch `origin/x`, for a create row the new branch name. */
  name: string;
  /** What `switch` is asked to go to (the name; a create row has none). */
  target: string;
  current: boolean;
  previous: boolean;
  ahead: number;
  behind: number;
  parked?: number;
  /** Whole days since the newest commit, set only when it counts as stale. */
  staleDays?: number;
  author: string;
  /** Seconds, the newest commit (0 for a tag). */
  committed: number;
  /** Where a create row starts from. */
  start?: string;
  /** Lower-case name and author, made once. */
  lowName: string;
  lowAuthor: string;
}

/** The rows for `overviews` (in the order given) and the names of the tags. */
export function toRows(overviews: readonly BranchOverview[], now: number): SwitcherRow[] {
  return overviews.map((o) => {
    const days = Math.floor((now - o.last_commit.unix) / 86_400);
    return {
      key: `${o.kind}:${o.name}`,
      kind: o.kind,
      name: o.name,
      target: o.name,
      current: o.current,
      previous: o.previous === true,
      ahead: o.ahead,
      behind: o.behind,
      parked: o.parked,
      staleDays: !o.current && o.last_commit.unix > 0 && days >= STALE_DAYS ? days : undefined,
      author: o.last_commit.author,
      committed: o.last_commit.unix,
      lowName: o.name.toLowerCase(),
      lowAuthor: o.last_commit.author.toLowerCase(),
    };
  });
}

export function tagRows(tags: readonly string[]): SwitcherRow[] {
  return tags.map((name) => ({
    key: `tag:${name}`,
    kind: "tag",
    name,
    target: name,
    current: false,
    previous: false,
    ahead: 0,
    behind: 0,
    author: "",
    committed: 0,
    lowName: name.toLowerCase(),
    lowAuthor: "",
  }));
}

/** The words of a query, lower case. */
export function words(query: string): string[] {
  return query.toLowerCase().split(/\s+/).filter(Boolean);
}

/** The score of one word in `text` (the kit's rule: a subsequence, runs and word starts count),
 *  or -1 when it does not match. */
function scoreWord(word: string, text: string): number {
  // A plain substring is the common case and the best one: score it directly.
  const at = text.indexOf(word);
  if (at >= 0) {
    let s = word.length * 4 - 3;
    if (at === 0 || /[\s:/._-]/.test(text.charAt(at - 1))) s += 5;
    return s - at * 0.01;
  }
  let score = 0;
  let from = 0;
  let prev = -2;
  for (let k = 0; k < word.length; k++) {
    const i = text.indexOf(word.charAt(k), from);
    if (i < 0) return -1;
    score += 1;
    if (i === prev + 1) score += 3;
    if (i === 0 || /[\s:/._-]/.test(text.charAt(i - 1))) score += 5;
    prev = i;
    from = i + 1;
  }
  return score - text.indexOf(word.charAt(0)) * 0.01;
}

/** Score of a row for the words, or -1: every word must match the name (fuzzy) or be part of
 *  the author's name (plain, a fuzzy match over a whole name would find far too much); words
 *  that match the name count more, so a branch whose name says it comes before one whose
 *  author does. */
export function scoreRow(ws: readonly string[], row: SwitcherRow): number {
  let total = 0;
  for (const w of ws) {
    const a = scoreWord(w, row.lowName);
    if (a >= 0) {
      total += a + 20;
    } else if (row.lowAuthor.includes(w)) {
      total += w.length;
    } else {
      return -1;
    }
  }
  return total;
}

export interface Filtered {
  /** At most `LIMIT` rows, in display order. */
  rows: SwitcherRow[];
  /** How many matched beyond `LIMIT`. */
  more: number;
}

/** Branch rows (and, when something is typed, tag rows) for `query`. Without input: `branches`
 *  as given (the order of `branches_list`), no tags. */
export function filterRows(branches: readonly SwitcherRow[], tags: readonly SwitcherRow[], query: string): Filtered {
  const ws = words(query);
  if (ws.length === 0) return { rows: branches.slice(0, LIMIT), more: Math.max(0, branches.length - LIMIT) };
  const scored: { row: SwitcherRow; score: number; i: number }[] = [];
  let i = 0;
  for (const row of branches) {
    const score = scoreRow(ws, row);
    if (score >= 0) scored.push({ row, score, i });
    i++;
  }
  for (const row of tags) {
    // A tag is a weaker answer than a branch of the same name.
    const score = scoreRow(ws, row);
    if (score >= 0) scored.push({ row, score: score - 8, i: i++ });
  }
  scored.sort((a, b) => b.score - a.score || a.i - b.i);
  return { rows: scored.slice(0, LIMIT).map((s) => s.row), more: Math.max(0, scored.length - LIMIT) };
}

/** Indices of `name` the words matched, for highlighting (the kit's `fuzzyPositions` on the
 *  lower-case name, so only the visible rows pay for it). */
export function highlight(ws: readonly string[], name: string): number[] {
  const low = name.toLowerCase();
  const out = new Set<number>();
  for (const w of ws) {
    const at = low.indexOf(w);
    if (at >= 0) {
      for (let k = 0; k < w.length; k++) out.add(at + k);
      continue;
    }
    let from = 0;
    const found: number[] = [];
    for (let k = 0; k < w.length; k++) {
      const i = low.indexOf(w.charAt(k), from);
      if (i < 0) return [];
      found.push(i);
      from = i + 1;
    }
    for (const i of found) out.add(i);
  }
  return [...out].sort((a, b) => a - b);
}

/** What typing offers to start a new branch from, in the order ⇥ cycles: the branch you are on,
 *  the commit selected in the window (if any, and not just the tip of that branch, `currentTip`),
 *  then the branches the query matches. */
export function startPoints(
  current: string | null,
  selectedCommit: string | undefined,
  matching: readonly SwitcherRow[],
  currentTip: string | null = null,
): string[] {
  const out: string[] = [];
  const add = (s: string | null | undefined) => {
    if (s && !out.includes(s)) out.push(s);
  };
  add(current ?? "HEAD");
  if (selectedCommit !== currentTip) add(selectedCommit);
  for (const r of matching) {
    if (r.kind === "create" || r.kind === "tag") continue;
    add(r.target);
    if (out.length >= 8) break;
  }
  return out;
}

/** The "Create branch" row for `query`, or `null` when the name is empty, taken or not allowed
 *  (`problem`: the reason the kit's `refNameProblem` gives). */
export function createRow(query: string, existing: readonly SwitcherRow[], start: string, problem: (name: string) => string | null): SwitcherRow | null {
  const name = query.trim();
  if (name === "" || /\s/.test(name)) return null;
  if (existing.some((r) => r.kind === "local" && r.name === name)) return null;
  if (problem(name)) return null;
  return {
    key: "create",
    kind: "create",
    name,
    target: "",
    current: false,
    previous: false,
    ahead: 0,
    behind: 0,
    author: "",
    committed: 0,
    start,
    lowName: name.toLowerCase(),
    lowAuthor: "",
  };
}

/** "3 d", "5 h" … for the age pill of a row; branches use whole days only (`staleDays`). */
export function ageText(days: number): string {
  if (days >= 730) return `${Math.floor(days / 365)}y`;
  if (days >= 60) return `${Math.floor(days / 30)}mo`;
  return `${days}d`;
}

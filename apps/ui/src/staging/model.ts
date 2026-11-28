// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Pure helpers of the staging view: which lines of a diff can be chosen, how a choice becomes the
// `GitPatchRequest` the backend takes, and how the keyboard moves through the choosable lines.
// No Svelte here, so `model.test.ts` covers it.

import type { GitDiff, GitHunkSelection, GitIndexDiff, GitPatchRequest } from "@tailor-kit/git-ui/types";

/** A line of a hunk: `hunk:line`, the key `chosen` sets hold. */
export const lineKey = (hunk: number, line: number): string => `${hunk}:${line}`;

/** The changed (added or removed) lines of `diff` in reading order; context lines cannot be chosen. */
export function choosable(diff: GitDiff): { hunk: number; line: number }[] {
  const out: { hunk: number; line: number }[] = [];
  diff.hunks.forEach((h, hunk) => h.lines.forEach((l, line) => l.kind !== "context" && out.push({ hunk, line })));
  return out;
}

/** The changed lines of one hunk. */
export function hunkLines(diff: GitDiff, hunk: number): number[] {
  return (diff.hunks[hunk]?.lines ?? []).flatMap((l, i) => (l.kind === "context" ? [] : [i]));
}

/** Toggles every changed line of a hunk: all chosen already means none, else all. */
export function toggleHunk(diff: GitDiff, chosen: ReadonlySet<string>, hunk: number): Set<string> {
  const next = new Set(chosen);
  const lines = hunkLines(diff, hunk);
  const all = lines.every((l) => next.has(lineKey(hunk, l)));
  for (const l of lines) all ? next.delete(lineKey(hunk, l)) : next.add(lineKey(hunk, l));
  return next;
}

export function toggleLine(chosen: ReadonlySet<string>, hunk: number, line: number): Set<string> {
  const next = new Set(chosen);
  const key = lineKey(hunk, line);
  next.has(key) ? next.delete(key) : next.add(key);
  return next;
}

/** "none" | "some" | "all" of a hunk's changed lines, for the hunk checkbox. */
export function hunkState(diff: GitDiff, chosen: ReadonlySet<string>, hunk: number): "none" | "some" | "all" {
  const lines = hunkLines(diff, hunk);
  const n = lines.filter((l) => chosen.has(lineKey(hunk, l))).length;
  return n === 0 ? "none" : n === lines.length ? "all" : "some";
}

/** How many changed lines are chosen. */
export function chosenCount(diff: GitDiff, chosen: ReadonlySet<string>): number {
  return choosable(diff).filter((c) => chosen.has(lineKey(c.hunk, c.line))).length;
}

/** The request for the chosen lines: a hunk with all its changed lines chosen is named whole. */
export function toPatch(d: GitIndexDiff, chosen: ReadonlySet<string>): GitPatchRequest {
  const hunks: GitHunkSelection[] = [];
  d.diff.hunks.forEach((_, hunk) => {
    const state = hunkState(d.diff, chosen, hunk);
    if (state === "none") return;
    if (state === "all") hunks.push({ hunk });
    else hunks.push({ hunk, lines: hunkLines(d.diff, hunk).filter((l) => chosen.has(lineKey(hunk, l))) });
  });
  return { path: d.diff.path, side: d.side, old: d.old, new: d.new, hunks };
}

/** The next choosable line after `from` (`step` 1) or before it (`step` -1), staying at the end;
 *  `from` `null` starts at the first (or last) one. */
export function moveCursor(
  diff: GitDiff,
  from: { hunk: number; line: number } | null,
  step: 1 | -1,
): { hunk: number; line: number } | null {
  const all = choosable(diff);
  if (all.length === 0) return null;
  if (!from) return step === 1 ? all[0]! : all[all.length - 1]!;
  const at = all.findIndex((c) => c.hunk === from.hunk && c.line === from.line);
  return all[Math.min(Math.max(at + step, 0), all.length - 1)] ?? all[0]!;
}

/** What a file of the working copy looks like in the index, for the list: nothing staged, all of
 *  its changes staged, or some. */
export type StageState = "none" | "some" | "all";

export function stageState(staged: GitDiff, unstaged: GitDiff): StageState {
  const hasStaged = staged.binary || staged.hunks.length > 0;
  const hasRest = unstaged.binary || unstaged.hunks.length > 0;
  if (!hasStaged) return "none";
  return hasRest ? "some" : "all";
}

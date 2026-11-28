// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The logic of the changes view (wave 8, strand C) without any view: how the files are grouped,
// what is chosen for the commit (whole files and single lines, in memory until the commit), what
// the commit button says and which way the commit takes. No Svelte here, so `model.test.ts`
// covers it. Nothing is stored: the repository is the truth (product principle 1), the choice is
// only what the user ticked since the last reload.

import type { GitDiff, GitWorkingFile } from "@tailor-kit/git-ui/types";

import { choosable, lineKey } from "../staging/model";

export type Group = "conflicts" | "staged" | "changes";

export const GROUP_TITLE: Record<Group, string> = {
  conflicts: "Conflicts",
  staged: "Staged",
  changes: "Changes",
};

/** The files a rename covers: itself and the old path. */
export const pathsOf = (f: GitWorkingFile): string[] => (f.from ? [f.path, f.from] : [f.path]);

/** The path as `GitApi.commit` takes it (no leading slash). */
export const bare = (path: string): string => path.replace(/^\//, "");

/** Which group a file sits in: a conflict first, then what is fully in the index, else the rest
 *  (a file with some of its changes staged is still "Changes": the rest is what can be chosen). */
export function groupOf(f: GitWorkingFile): Group {
  if (f.state === "conflicted") return "conflicts";
  if (f.staged !== undefined && !f.unstaged) return "staged";
  return "changes";
}

export interface FileGroup {
  group: Group;
  title: string;
  files: GitWorkingFile[];
}

/** Rows of a rename's old path are folded into the new one. */
export function visible(files: readonly GitWorkingFile[]): GitWorkingFile[] {
  const from = new Set(files.flatMap((f) => (f.from ? [f.from] : [])));
  return files.filter((f) => !(f.state === "deleted" && from.has(f.path)));
}

/** Conflicts, Staged, Changes, each by path; a group without files is left out. */
export function groups(files: readonly GitWorkingFile[]): FileGroup[] {
  const out: FileGroup[] = [];
  const rows = visible(files);
  for (const group of ["conflicts", "staged", "changes"] as const) {
    const list = rows.filter((f) => groupOf(f) === group).sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0));
    if (list.length > 0) out.push({ group, title: GROUP_TITLE[group], files: list });
  }
  return out;
}

/** The files in the order the list shows them (what ↑/↓ walks). */
export const order = (files: readonly GitWorkingFile[]): GitWorkingFile[] => groups(files).flatMap((g) => g.files);

/** The file `delta` places away from `current`, staying at the ends; the first one without a current. */
export function step(files: readonly GitWorkingFile[], current: string | null, delta: number): string | null {
  const list = order(files);
  if (list.length === 0) return null;
  const at = list.findIndex((f) => f.path === current);
  if (at < 0) return list[delta < 0 ? list.length - 1 : 0]!.path;
  return list[Math.min(list.length - 1, Math.max(0, at + delta))]!.path;
}

/** The directory and name of a path for a row: `src/app`, `main.ts`. */
export function split(path: string): { dir: string; name: string } {
  const p = bare(path);
  const at = p.lastIndexOf("/");
  return at < 0 ? { dir: "", name: p } : { dir: p.slice(0, at), name: p.slice(at + 1) };
}

// ---- what is chosen ----

/** What the user ticked: files left out, and for a file some of whose lines are left out, those
 *  lines (`hunk:line` keys of the file's unstaged diff). */
export interface Choice {
  excluded: ReadonlySet<string>;
  skipped: Readonly<Record<string, ReadonlySet<string>>>;
}

export const EMPTY: Choice = { excluded: new Set(), skipped: {} };

export type Tick = "all" | "some" | "none";

/** Only a modified file with changes outside the index can be chosen line by line. */
export const lineChoosable = (f: GitWorkingFile): boolean => f.state === "modified" && f.unstaged && f.kind === undefined;

export function tickOf(f: GitWorkingFile, choice: Choice, diff: GitDiff | null): Tick {
  if (f.state === "conflicted") return "none";
  if (choice.excluded.has(f.path)) return "none";
  const skipped = choice.skipped[f.path];
  if (!skipped || skipped.size === 0 || !diff) return "all";
  const lines = choosable(diff);
  const left = lines.filter((l) => !skipped.has(lineKey(l.hunk, l.line))).length;
  return left === 0 ? "none" : left === lines.length ? "all" : "some";
}

export function toggleFile(choice: Choice, f: GitWorkingFile, on: boolean): Choice {
  const excluded = new Set(choice.excluded);
  const skipped = { ...choice.skipped };
  // Ticking a file takes all of it; unticking leaves it out.
  delete skipped[f.path];
  if (on) excluded.delete(f.path);
  else excluded.add(f.path);
  return { excluded, skipped };
}

/** The skipped lines of `f` as a fresh set: all of them when the file is left out as a whole. */
function skippedOf(choice: Choice, f: GitWorkingFile, diff: GitDiff): Set<string> {
  return choice.excluded.has(f.path) ? new Set(choosable(diff).map((l) => lineKey(l.hunk, l.line))) : new Set(choice.skipped[f.path] ?? []);
}

function withSkipped(choice: Choice, f: GitWorkingFile, diff: GitDiff, skipped: Set<string>): Choice {
  const excluded = new Set(choice.excluded);
  excluded.delete(f.path);
  const next = { ...choice.skipped };
  const left = choosable(diff).filter((l) => !skipped.has(lineKey(l.hunk, l.line))).length;
  if (left === 0) {
    // Nothing of the file is left: it is left out as a whole.
    excluded.add(f.path);
    delete next[f.path];
  } else if (skipped.size === 0) delete next[f.path];
  else next[f.path] = skipped;
  return { excluded, skipped: next };
}

/** Ticks or unticks one line; a file whose every line is unticked is left out as a whole. */
export function toggleLineChoice(choice: Choice, f: GitWorkingFile, diff: GitDiff, hunk: number, line: number): Choice {
  const skipped = skippedOf(choice, f, diff);
  const key = lineKey(hunk, line);
  if (skipped.has(key)) skipped.delete(key);
  else skipped.add(key);
  return withSkipped(choice, f, diff, skipped);
}

/** Ticks or unticks every changed line of one hunk. */
export function toggleHunkChoice(choice: Choice, f: GitWorkingFile, diff: GitDiff, hunk: number): Choice {
  const skipped = skippedOf(choice, f, diff);
  const keys = choosable(diff)
    .filter((l) => l.hunk === hunk)
    .map((l) => lineKey(l.hunk, l.line));
  const allOn = keys.every((k) => !skipped.has(k));
  for (const k of keys) {
    if (allOn) skipped.add(k);
    else skipped.delete(k);
  }
  return withSkipped(choice, f, diff, skipped);
}

/** The lines of `diff` that are ticked for `f` (`hunk:line` keys). */
export function chosenKeys(f: GitWorkingFile, choice: Choice, diff: GitDiff): Set<string> {
  if (choice.excluded.has(f.path)) return new Set();
  const skipped = choice.skipped[f.path] ?? new Set<string>();
  return new Set(
    choosable(diff)
      .map((l) => lineKey(l.hunk, l.line))
      .filter((k) => !skipped.has(k)),
  );
}

/** Drops the choice of files that are gone and of lines whose diff changed (`valid` says it did not). */
export function prune(choice: Choice, files: readonly GitWorkingFile[], valid: (path: string) => boolean): Choice {
  const present = new Set(files.map((f) => f.path));
  const excluded = new Set([...choice.excluded].filter((p) => present.has(p)));
  const skipped: Record<string, ReadonlySet<string>> = {};
  for (const [p, s] of Object.entries(choice.skipped)) if (present.has(p) && valid(p)) skipped[p] = s;
  return { excluded, skipped };
}

// ---- the commit ----

export interface CommitSet {
  /** Files that go in whole. */
  whole: GitWorkingFile[];
  /** Files with some of their lines ticked. */
  partial: GitWorkingFile[];
  /** Files in the index that the user left out: they come out of it before the commit. */
  unstage: GitWorkingFile[];
}

export function commitSet(files: readonly GitWorkingFile[], choice: Choice, diffs: Readonly<Record<string, GitDiff | undefined>>): CommitSet {
  const whole: GitWorkingFile[] = [];
  const partial: GitWorkingFile[] = [];
  const unstage: GitWorkingFile[] = [];
  for (const f of visible(files)) {
    if (f.state === "conflicted") continue;
    const tick = tickOf(f, choice, diffs[f.path] ?? null);
    if (tick === "none") {
      if (f.staged !== undefined) unstage.push(f);
    } else if (tick === "some") partial.push(f);
    else whole.push(f);
  }
  return { whole, partial, unstage };
}

/** Every path the commit touches, as `GitApi.commit` takes them. */
export const commitPaths = (set: CommitSet): string[] => [...set.whole, ...set.partial].flatMap(pathsOf).map(bare);

/** The commit goes through the index when something is partial or a staged file is left out. */
export const needsIndex = (set: CommitSet): boolean => set.partial.length > 0 || set.unstage.length > 0;

export const countOf = (set: CommitSet): number => set.whole.length + set.partial.length;

/** "Commit 3 files", "Amend 2 files", "Amend commit" (nothing added), "Commit". */
export function commitLabel(count: number, amend: boolean): string {
  if (amend) return count === 0 ? "Amend commit" : `Amend ${count} ${count === 1 ? "file" : "files"}`;
  return count === 0 ? "Commit" : `Commit ${count} ${count === 1 ? "file" : "files"}`;
}

/** What can stop a commit, in plain words; `null`: nothing. */
export function commitProblem(opts: { message: string; count: number; amend: boolean; conflicted: number; merging: boolean }): string | null {
  if (opts.conflicted > 0) return `Resolve the ${opts.conflicted === 1 ? "conflict" : "conflicts"} first.`;
  if (opts.message.trim() === "") return "Write a message.";
  if (opts.count === 0 && !opts.amend && !opts.merging) return "Tick at least one file.";
  return null;
}

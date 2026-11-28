// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand D: the numbers of the compare view (docs/wellen/welle-8.md, 7.3) that are not the
// core's: the +/− of a file from its line diff, and the widths of the bars drawn from them.

import type { GitDiff, GitRef } from "@tailor-kit/git-ui/types";

export interface LineCounts {
  added: number;
  removed: number;
}

/** Lines added and removed in a diff; a binary file has none to count. */
export function countLines(diff: GitDiff): LineCounts {
  let added = 0;
  let removed = 0;
  for (const hunk of diff.hunks) {
    for (const line of hunk.lines) {
      if (line.kind === "added") added++;
      else if (line.kind === "removed") removed++;
    }
  }
  return { added, removed };
}

/** The bar of one file in percent of the bar's width: both parts scaled by the largest change in
 *  the list, so the longest bar is full and a small change is still visible. */
export function barWidths(counts: LineCounts, largest: number): { add: number; del: number } {
  if (largest <= 0) return { add: 0, del: 0 };
  const scale = (n: number) => (n === 0 ? 0 : Math.max(4, Math.round((n / largest) * 100)));
  const total = counts.added + counts.removed;
  const whole = scale(total);
  if (total === 0) return { add: 0, del: 0 };
  const add = Math.round((counts.added / total) * whole);
  return { add, del: whole - add };
}

export interface RefChoice {
  value: string;
  label: string;
}

/** What the two pickers offer: local branches, then remote branches, then tags; no `HEAD`. */
export function refChoices(refs: GitRef[]): RefChoice[] {
  const order = { local: 0, remote: 1, tag: 2, head: 3 } as const;
  return refs
    .filter((r) => r.kind !== "head")
    .sort((a, b) => order[a.kind] - order[b.kind] || a.name.localeCompare(b.name))
    .map((r) => ({ value: r.name, label: r.kind === "tag" ? `tag ${r.name}` : r.name }));
}

/** The first choice of the pickers: the checked-out branch against its upstream (or the default). */
export function defaults(refs: GitRef[], branch: string | null, upstream: string | null): { left: string; right: string } {
  const names = new Set(refs.map((r) => r.name));
  const left = branch ?? refs.find((r) => r.current && r.kind === "local")?.name ?? "";
  const fallback = ["origin/main", "origin/master", "main", "master"].find((n) => n !== left && names.has(n));
  const right = (upstream && names.has(upstream) ? upstream : undefined) ?? fallback ?? "";
  return { left, right };
}

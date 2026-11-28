// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Words of the dry-run preview (wave 2, strand C).

import type { GitFileChange, GitRefMove } from "@tailor-kit/git-ui/types";

export const CHANGE_LABEL: Partial<Record<GitFileChange, string>> = {
  added: "added",
  modified: "changed",
  deleted: "deleted",
  renamed: "renamed",
};

const short = (oid: string | null) => (oid ? oid.slice(0, 7) : "");

/** `refs/heads/main` → `main`, `refs/remotes/origin/main` → `origin/main`. */
export function refName(full: string): string {
  return full.replace(/^refs\/(heads|tags|remotes)\//, "");
}

/** One ref move in words: "main: 1a2b3c4 → 5d6e7f8", "feature: deleted (was 1a2b3c4)". */
export function refLine(r: GitRefMove): string {
  const name = refName(r.name);
  if (!r.after) return `${name}: deleted (was ${short(r.before)})`;
  if (!r.before) return `${name}: new at ${short(r.after)}`;
  return `${name}: ${short(r.before)} → ${short(r.after)}`;
}

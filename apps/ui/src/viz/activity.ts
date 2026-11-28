// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// File activity for the file tree (wave 8, strand E; V9): from the churn of the last days, one
// entry per file and one per folder above it. Plain functions, tested without a browser.

import type { FileActivity } from "@tailor-kit/git-ui";

import type { FileChurn } from "../commands/types";

export const ACTIVITY_DAYS = 90;

/** How much each file and folder changed: a folder adds up the commits of the files below it (a
 *  commit that touched two files of a folder counts twice there: it is a measure of churn, not a
 *  count of commits). `share` is relative to the busiest entry, the root left out. */
export function activityIndex(files: readonly FileChurn[], days = ACTIVITY_DAYS): Map<string, FileActivity> {
  const sums = new Map<string, { changes: number; last: number }>();
  const add = (path: string, f: FileChurn) => {
    const e = sums.get(path) ?? { changes: 0, last: 0 };
    e.changes += f.commits;
    e.last = Math.max(e.last, f.last_change);
    sums.set(path, e);
  };
  for (const f of files) {
    const path = f.path.startsWith("/") ? f.path : `/${f.path}`;
    add(path, f);
    for (let i = path.lastIndexOf("/"); i > 0; i = path.lastIndexOf("/", i - 1)) add(path.slice(0, i), f);
  }
  const max = Math.max(1, ...[...sums.values()].map((e) => e.changes));
  return new Map([...sums].map(([path, e]) => [path, { changes: e.changes, last: e.last, share: e.changes / max, days }]));
}

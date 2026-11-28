// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The radar as a picture (wave 8, strand E; V5): the forecasts of the radar as a matrix of files
// (rows) against the other sides of a merge (columns). Plain functions, tested without a browser.

import type { RadarCellState, RadarColumn, RadarRow } from "@tailor-kit/git-ui";

import type { ConflictForecast } from "../commands/types";
import { targetName } from "./radar-state.svelte";

const KIND: Record<ConflictForecast["target"]["kind"], string> = {
  upstream: "Upstream",
  "default-branch": "Default branch",
  "pull-request": "Pull request",
};

export interface RadarMatrixData {
  columns: RadarColumn[];
  rows: RadarRow[];
}

/** The matrix of `forecasts`: a column for each, a row for each file any of them changes, sorted by
 *  path. A file the other side changes too is `conflict` when lines collide, `local` when only a
 *  local change is in the way, else `clean`; a file one side leaves alone is `none`. */
export function radarMatrix(forecasts: readonly ConflictForecast[]): RadarMatrixData {
  const columns: RadarColumn[] = forecasts.map((f) => ({ id: f.reference, label: targetName(f), kind: KIND[f.target.kind] }));
  const rows = new Map<string, RadarRow & { cells: Record<string, RadarCellState>; notes: Record<string, string> }>();
  const row = (path: string) => {
    let r = rows.get(path);
    if (!r) {
      r = { path, cells: {}, notes: {} };
      rows.set(path, r);
    }
    return r;
  };
  for (const f of forecasts) {
    for (const file of f.files) {
      const r = row(file.path);
      if (file.conflicts.length > 0) {
        r.cells[f.reference] = "conflict";
        r.notes[f.reference] = file.conflicts.join(", ");
      } else {
        r.cells[f.reference] = "clean";
      }
    }
    for (const path of f.uncommitted ?? []) {
      const p = path.startsWith("/") ? path : `/${path}`;
      const r = row(p);
      if (r.cells[f.reference] !== "conflict") r.cells[f.reference] = "local";
    }
  }
  return { columns, rows: [...rows.values()].sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0)) };
}

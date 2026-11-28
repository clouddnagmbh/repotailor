// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8 (interface): the history behind "back" and "forward" (docs/wellen/welle-8.md, section 6).
// One list of stops per window, in memory only, never on disk. A stop names a view of the main
// area and what is selected in it; going back reopens it and never changes a repository (the
// operation "previous branch" is a different thing and lives in `Backend.back`).
//
// Strand A consumes it (context bar buttons, ⌘[ ⌘], mouse buttons 4 and 5, the shell records
// every view and selection), `MemoryNavHistory` is the implementation; `wave8/back` may replace
// it by one with the same interface.

import type { NavEntry, NavSelection } from "@tailor-kit/git-ui";

export type { NavEntry, NavSelection };

/** The most stops kept; the oldest go first. */
export const NAV_MAX_ENTRIES = 100;
/** A selection inside the same view within this time replaces the current stop instead of adding
 *  one, so moving through a list with the arrow keys does not flood the history. */
export const NAV_REPLACE_MS = 1000;

export interface NavHistory {
  /** The stop the window is on; `null` before the first one. */
  readonly current: NavEntry | null;
  readonly canBack: boolean;
  readonly canForward: boolean;
  /** How many stops are kept (at most `NAV_MAX_ENTRIES`). */
  readonly size: number;
  /** Something was opened or selected: a new stop, and the stops that were "forward" go. The
   *  same stop again changes nothing; a selection in the same view and tab within
   *  `NAV_REPLACE_MS` replaces the current stop. */
  record(entry: NavEntry): void;
  /** One stop back; it becomes current. `undefined` at the start. */
  back(): NavEntry | undefined;
  forward(): NavEntry | undefined;
  /** Forgets the stops of a closed tab (`tab` absent: all). */
  forget(tab?: string): void;
  /** Called after every change (record, back, forward, forget); returns the way to stop. */
  subscribe(listener: () => void): () => void;
}

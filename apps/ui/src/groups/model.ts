// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Repository groups in the tab bar and in the quick switcher (wave 7, strand B): pure functions on
// the `RepoSet`, so the layout and the filter are tested without a browser.

import type { RepoGroup, RepoSet, RepoTab } from "../commands/types";

/** One thing in the tab bar: a tab, or the header of a group. */
export type BarItem =
  | { kind: "tab"; tab: RepoTab; /** Index in `set.tabs` (what reorder takes). */ index: number; group: RepoGroup | null }
  | { kind: "group"; group: RepoGroup; /** Open members. */ open: number; /** All members, open or not. */ total: number; hasActive: boolean };

/** Ungrouped tabs first in their order, then each group as a section: its header, and (unless it
 *  is collapsed) its open members in the group's order. A group without open members still shows
 *  its header, so it can be opened. */
export function barItems(set: RepoSet): BarItem[] {
  const groups = set.groups ?? [];
  const groupOf = new Map<string, RepoGroup>();
  for (const g of groups) for (const r of g.repos) groupOf.set(r, g);
  const index = new Map(set.tabs.map((t, i) => [t.id, i] as const));
  const items: BarItem[] = [];
  set.tabs.forEach((tab, i) => {
    if (!groupOf.has(tab.id)) items.push({ kind: "tab", tab, index: i, group: null });
  });
  for (const group of groups) {
    const open = group.repos.filter((r) => index.has(r));
    items.push({
      kind: "group",
      group,
      open: open.length,
      total: group.repos.length,
      hasActive: set.active !== null && open.includes(set.active),
    });
    if (group.collapsed) continue;
    for (const id of open) {
      const i = index.get(id)!;
      items.push({ kind: "tab", tab: set.tabs[i]!, index: i, group });
    }
  }
  return items;
}

/** The open tabs in the order the tab bar shows them: ungrouped first, then each group in order;
 *  members of a collapsed group are not on screen and are skipped. The number shortcuts and
 *  Ctrl+Tab follow this order. */
export function visibleTabs(set: RepoSet): RepoTab[] {
  return barItems(set).flatMap((i) => (i.kind === "tab" ? [i.tab] : []));
}

export function groupOfRepo(set: RepoSet, repo: string): RepoGroup | null {
  return (set.groups ?? []).find((g) => g.repos.includes(repo)) ?? null;
}

export interface ScopedQuery {
  /** The group the query names; `null` without a `group:` prefix. */
  group: RepoGroup | null;
  /** True when the query has the prefix but no group matches it. */
  unknown: boolean;
  /** What is left to filter by. */
  rest: string;
}

const PREFIX = "group:";

/** Reads a leading `group:<name>` of the quick switcher's query. The name is matched as the
 *  longest group name the text starts with (names may contain spaces), otherwise the first word is
 *  taken as the start of a name; case does not matter. */
export function parseGroupQuery(query: string, groups: readonly RepoGroup[]): ScopedQuery {
  const q = query.trimStart();
  if (!q.toLowerCase().startsWith(PREFIX)) return { group: null, unknown: false, rest: query };
  const text = q.slice(PREFIX.length).trimStart();
  const lower = text.toLowerCase();
  const exact = [...groups]
    .sort((a, b) => b.name.length - a.name.length)
    .find((g) => {
      const n = g.name.toLowerCase();
      return lower.startsWith(n) && (lower.length === n.length || /\s/.test(lower[n.length]!));
    });
  if (exact) return { group: exact, unknown: false, rest: text.slice(exact.name.length).trimStart() };
  const word = text.split(/\s+/, 1)[0] ?? "";
  const rest = text.slice(word.length).trimStart();
  const prefix = groups.find((g) => g.name.toLowerCase().startsWith(word.toLowerCase()));
  return prefix && word !== "" ? { group: prefix, unknown: false, rest } : { group: null, unknown: true, rest };
}

/** The tab id behind a quick switcher entry id (`open:<id>`, `recent:<id>`); `null` for commands. */
function repoOfEntry(entryId: string): string | null {
  const m = /^(?:open|recent):(.*)$/s.exec(entryId);
  return m ? m[1]! : null;
}

/** Narrows the switcher's entries to the group named by the query and returns the rest of the
 *  query for the fuzzy filter. Without a `group:` prefix nothing changes. Commands do not belong
 *  to a group and drop out while one is chosen. */
export function scopeEntries<E extends { id: string }>(
  entries: readonly E[],
  query: string,
  groups: readonly RepoGroup[],
): { entries: readonly E[]; rest: string } {
  const scoped = parseGroupQuery(query, groups);
  if (!scoped.group) return scoped.unknown ? { entries: [], rest: scoped.rest } : { entries, rest: query };
  const members = new Set(scoped.group.repos);
  return {
    entries: entries.filter((e) => {
      const repo = repoOfEntry(e.id);
      return repo !== null && members.has(repo);
    }),
    rest: scoped.rest,
  };
}

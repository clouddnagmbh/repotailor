// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Plain functions of the statistics view (wave 8, strand E; V10): the numbers as the graphics take
// them. No ranking anywhere: lists are sorted by name, never by count.

import type { BarItem, TrendPoint } from "@tailor-kit/git-ui";

import type { AuthorCount, DayCount } from "../commands/types";

const DAY = 86_400;
export const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] as const;
export const HOURS = Array.from({ length: 24 }, (_, h) => String(h).padStart(2, "0"));

/** Commits per week (weeks start on Monday, UTC), from the first to the last week with a commit,
 *  empty weeks as 0 so the line shows the pauses. */
export function weeklyTrend(days: readonly DayCount[]): TrendPoint[] {
  if (days.length === 0) return [];
  const weeks = new Map<number, number>();
  for (const d of days) {
    const unix = Date.parse(`${d.day}T00:00:00Z`) / 1000;
    const dow = (new Date(unix * 1000).getUTCDay() + 6) % 7;
    const start = unix - dow * DAY;
    weeks.set(start, (weeks.get(start) ?? 0) + d.commits);
  }
  const keys = [...weeks.keys()];
  const first = Math.min(...keys);
  const last = Math.max(...keys);
  const out: TrendPoint[] = [];
  for (let t = first; t <= last; t += 7 * DAY) out.push({ time: t, value: weeks.get(t) ?? 0 });
  return out;
}

/** The authors as bars, by name (then address), never by count. */
export function authorBars(authors: readonly AuthorCount[]): BarItem[] {
  return [...authors]
    .sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : a.email < b.email ? -1 : a.email > b.email ? 1 : 0))
    .map((a) => ({ id: `${a.name}\0${a.email}`, label: a.name, value: a.commits, detail: a.email }));
}

/** `path` as the core wants it: leading `/`, no trailing one; empty: the whole repository. */
export function normalizePath(text: string): string | undefined {
  const t = text.trim().replace(/\/+$/, "");
  if (t === "" || t === "/") return undefined;
  return t.startsWith("/") ? t : `/${t}`;
}

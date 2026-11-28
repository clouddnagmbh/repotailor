// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The command palette (⌘K), docs/wellen/welle-8.md decision 1: one list of everything that can
// be done, found by typing; the first character picks a mode. Pure functions: parsing the input,
// ranking, the history of what was run. The sources of the commands are in `collect.ts`.

/** `>` commands (the default), `#` commits, `@` branches and tags, `/` files, `?` help. */
export type Mode = "commands" | "commits" | "branches" | "files" | "help";

export const MODES: readonly { prefix: string; mode: Mode; title: string; hint: string }[] = [
  { prefix: ">", mode: "commands", title: "Commands", hint: "Every action, with its shortcut" },
  { prefix: "#", mode: "commits", title: "Commits", hint: "Find a commit by its message or author" },
  { prefix: "@", mode: "branches", title: "Branches and tags", hint: "Switch branch, or create one" },
  { prefix: "/", mode: "files", title: "Files", hint: "Open a file of this repository" },
  { prefix: "?", mode: "help", title: "Help", hint: "This list" },
];

/** The mode a text asks for and what is left after the prefix. */
export function parseQuery(text: string): { mode: Mode; rest: string } {
  const first = text.charAt(0);
  const m = MODES.find((x) => x.prefix === first);
  if (!m) return { mode: "commands", rest: text };
  return { mode: m.mode, rest: text.slice(1).replace(/^\s+/, "") };
}

/** One row of the list. */
export interface PaletteRow {
  /** Unique in the list; commands keep theirs between runs (the history is keyed by it). */
  id: string;
  title: string;
  /** Second, muted part of the line: the group of a command, the author of a commit … */
  detail?: string;
  /** Heading the command belongs to ("Branches", "Time machine", "AI" …). */
  group: string;
  icon?: string;
  /** An id of `SHORTCUTS`. */
  shortcut?: string;
  /** Short text as a pill after the title (the kit's `ExtensionAction.badge`). */
  badge?: string;
  /** More words that find it. */
  keywords?: string;
  /** In the AI group (the sparkle button of the context bar shows only these). */
  ai?: boolean;
  /** What the row is, for a test and for styling. */
  kind: "command" | "commit" | "file" | "help";
  /** One line shown under the list while the row is highlighted: what running it would do. A
   *  read; a command that changes the repository has one, so Enter is never a surprise. */
  plan?: () => Promise<PlanLine | null>;
  run: () => unknown;
}

/** The plan of a row as one line; `blocked`: running it would be refused, and why. */
export interface PlanLine {
  text: string;
  blocked: boolean;
}

const WORD_START = /[\s:/._-]/;

function scoreWord(word: string, text: string): number {
  const at = text.indexOf(word);
  if (at >= 0) {
    let s = word.length * 4 - 3;
    if (at === 0 || WORD_START.test(text.charAt(at - 1))) s += 5;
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
    if (i === 0 || WORD_START.test(text.charAt(i - 1))) score += 5;
    prev = i;
    from = i + 1;
  }
  return score - text.indexOf(word.charAt(0)) * 0.01;
}

/** Score of `row` for the words of the query (title first, keywords and group count less), or -1. */
export function scoreCommand(words: readonly string[], row: PaletteRow): number {
  const title = row.title.toLowerCase();
  const other = `${row.keywords ?? ""} ${row.group}`.toLowerCase();
  let total = 0;
  for (const w of words) {
    const a = scoreWord(w, title);
    if (a >= 0) {
      total += a + 10;
      continue;
    }
    const b = other.includes(w) ? w.length * 2 : -1;
    if (b < 0) return -1;
    total += b;
  }
  return total;
}

/** The commands for `query`. Without input: what was run most recently first (in the order of
 *  the history), then the rest by group and title. With input: the best match first; a command
 *  that was run before wins a tie and gets a small bonus. */
export function rankCommands(rows: readonly PaletteRow[], query: string, recent: readonly string[]): PaletteRow[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const rank = new Map(recent.map((id, i) => [id, i] as const));
  if (words.length === 0) {
    const used = rows.filter((r) => rank.has(r.id)).sort((a, b) => rank.get(a.id)! - rank.get(b.id)!);
    const groups: string[] = [];
    for (const r of rows) if (!groups.includes(r.group)) groups.push(r.group);
    const rest = rows
      .filter((r) => !rank.has(r.id))
      .sort((a, b) => groups.indexOf(a.group) - groups.indexOf(b.group) || a.title.localeCompare(b.title));
    return [...used, ...rest];
  }
  const scored: { row: PaletteRow; score: number; i: number }[] = [];
  rows.forEach((row, i) => {
    const s = scoreCommand(words, row);
    if (s < 0) return;
    const r = rank.get(row.id);
    scored.push({ row, score: s + (r === undefined ? 0 : Math.max(0.5, 5 - r * 0.25)), i });
  });
  return scored.sort((a, b) => b.score - a.score || a.i - b.i).map((s) => s.row);
}

/** The ids of the commands run most recently, newest first, at most `MAX_RECENT`. */
export const MAX_RECENT = 30;

export function remember(recent: readonly string[], id: string): string[] {
  return [id, ...recent.filter((x) => x !== id)].slice(0, MAX_RECENT);
}

const KEY = "repotailor.palette.recent";

/** The history of this device (a convenience of the window, not repository data). */
export function loadRecent(): string[] {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string").slice(0, MAX_RECENT) : [];
  } catch {
    return [];
  }
}

export function saveRecent(ids: readonly string[]): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(ids));
  } catch {
    // Storage may be blocked; the history then lasts until the window closes.
  }
}

/** The name of a command as people compare it: no "Git: " lead, no trailing dots. */
export function normalized(title: string): string {
  return title
    .toLowerCase()
    .replace(/^git:\s*/, "")
    .replace(/[….]+$/, "")
    .trim();
}

/** Keeps the first of every command that has the same normalized name (the product's own action
 *  before a kit wizard of the same name). */
export function dedupe(rows: readonly PaletteRow[]): PaletteRow[] {
  const seen = new Set<string>();
  const out: PaletteRow[] = [];
  for (const r of rows) {
    const key = `${normalized(r.title)}`;
    if (seen.has(key) || seen.has(`id:${r.id}`)) continue;
    seen.add(key);
    seen.add(`id:${r.id}`);
    out.push(r);
  }
  return out;
}

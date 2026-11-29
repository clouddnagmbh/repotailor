// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Pure helpers of the terminal search bar.

/** The search shortcut: ⌘F on macOS, Ctrl+Shift+F elsewhere. Plain Ctrl+F stays with the shell (readline). */
export function isSearchShortcut(e: Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "shiftKey" | "altKey">, mac: boolean): boolean {
  if (e.altKey || e.key.toLowerCase() !== "f") return false;
  return mac ? e.metaKey && !e.ctrlKey && !e.shiftKey : e.ctrlKey && e.shiftKey && !e.metaKey;
}

/** "3 of 12", "No results", or "" while nothing is searched. */
export function countLabel(query: string, index: number, count: number, tooMany = false): string {
  if (!query) return "";
  if (count === 0) return "No results";
  return `${index + 1} of ${count}${tooMany ? "+" : ""}`;
}

/** A short note when the query is not a valid regular expression, otherwise `null`. Never throws. */
export function regexProblem(query: string): string | null {
  if (!query) return null;
  try {
    new RegExp(query);
    return null;
  } catch {
    return "Not a valid regular expression";
  }
}

/** xterm decorations only take `#RRGGBB`; turn a CSS colour (`#rgb`, `#rrggbb`, `rgb()`) into it. */
export function toHex(color: string, fallback: string): string {
  const c = color.trim();
  let m = /^#([0-9a-f]{3})$/i.exec(c);
  if (m) return "#" + [...m[1]!].map((x) => x + x).join("").toLowerCase();
  m = /^#([0-9a-f]{6})(?:[0-9a-f]{2})?$/i.exec(c);
  if (m) return "#" + m[1]!.toLowerCase();
  m = /^rgba?\(\s*(\d+)[\s,]+(\d+)[\s,]+(\d+)/i.exec(c);
  if (m) return "#" + [m[1], m[2], m[3]].map((n) => Math.min(255, Number(n)).toString(16).padStart(2, "0")).join("");
  return fallback;
}

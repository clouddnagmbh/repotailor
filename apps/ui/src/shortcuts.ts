// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 8 (interface): the shortcut table of docs/wellen/welle-8.md, section 11, as data. Strand B
// owns this file and the dispatch; strands register what a shortcut does under its `id` through
// `Regions` (`"shortcut"`), so no strand edits `AppShell.svelte` for a key. The palette shows
// `shortcutLabel(id)` next to every command. Rule as before: a shortcut with the platform
// modifier works inside text fields, a bare letter never does.
//
// Notation: `Mod` is ⌘ on macOS and Ctrl on Windows; `Alt`, `Shift`, `Ctrl` are literal; the last
// part is `KeyboardEvent.key` (letters in lower case). `win` is the Windows spelling where it
// differs.

export interface ShortcutDef {
  /** Stable; what `Regions` and the palette refer to. */
  id: string;
  /** What it does, for the palette and the tooltips. */
  label: string;
  mac: string;
  win: string;
  /** `new` in wave 8, `existing` kept as it was. */
  status: "new" | "existing";
}

const both = (id: string, label: string, keys: string, status: ShortcutDef["status"]): ShortcutDef => ({ id, label, mac: keys, win: keys, status });

export const SHORTCUTS: readonly ShortcutDef[] = [
  both("palette", "Command palette", "Mod+k", "new"),
  both("branch-switcher", "Switch branch", "Mod+b", "new"),
  both("repo-switcher", "Switch repository", "Mod+p", "existing"),
  { id: "nav-back", label: "Back", mac: "Mod+[", win: "Alt+ArrowLeft", status: "new" },
  { id: "nav-forward", label: "Forward", mac: "Mod+]", win: "Alt+ArrowRight", status: "new" },
  both("sidebar-toggle", "Show or hide the sidebar", "Mod+\\", "new"),
  both("inspector-toggle", "Show or hide the inspector", "Mod+i", "new"),
  both("assistant-panel", "Open the add-on tab of the inspector", "Mod+Shift+a", "existing"),
  both("ai-message", "Suggest a commit message", "Mod+Shift+g", "new"),
  both("ai-explain", "Explain the selection", "Mod+Shift+e", "new"),
  both("message-focus", "Focus the commit message, or commit", "Mod+Enter", "existing"),
  both("undo", "Undo the last operation", "Mod+z", "existing"),
  { id: "pull", label: "Pull", mac: "Mod+Alt+ArrowDown", win: "Ctrl+Alt+ArrowDown", status: "new" },
  { id: "push", label: "Push", mac: "Mod+Alt+ArrowUp", win: "Ctrl+Alt+ArrowUp", status: "new" },
  both("fetch", "Fetch", "Mod+Shift+r", "new"),
  both("terminal", "Terminal", "Ctrl+`", "existing"),
  both("settings", "Settings", "Mod+,", "existing"),
  both("open-repository", "Open repository", "Mod+o", "existing"),
];

export function shortcut(id: string): ShortcutDef | undefined {
  return SHORTCUTS.find((s) => s.id === id);
}

interface Parsed {
  mod: boolean;
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  key: string;
}

function parse(spec: string, mac: boolean): Parsed {
  const parts = spec.split("+");
  // A trailing "+" is the key itself ("Mod++"); no entry uses it, `split` keeps it simple.
  const key = parts.pop() ?? "";
  const has = (m: string) => parts.includes(m);
  const mod = has("Mod");
  return { mod: mod && mac, ctrl: has("Ctrl") || (mod && !mac), alt: has("Alt"), shift: has("Shift"), key: key.toLowerCase() };
}

/** Whether `e` is the shortcut `def` on this platform. */
export function matchShortcut(e: Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "altKey" | "shiftKey">, mac: boolean, def: ShortcutDef): boolean {
  const p = parse(mac ? def.mac : def.win, mac);
  return e.metaKey === p.mod && e.ctrlKey === p.ctrl && e.altKey === p.alt && e.shiftKey === p.shift && e.key.toLowerCase() === p.key;
}

/** The shortcut as the platform writes it: `⌘⇧K` on macOS, `Ctrl+Shift+K` elsewhere. */
export function shortcutLabel(id: string, mac: boolean): string {
  const def = shortcut(id);
  if (!def) return "";
  const p = parse(mac ? def.mac : def.win, mac);
  const names: Record<string, string> = { arrowdown: "↓", arrowup: "↑", arrowleft: "←", arrowright: "→", enter: mac ? "↩" : "Enter" };
  const key = names[p.key] ?? (p.key.length === 1 ? p.key.toUpperCase() : p.key);
  if (mac) return `${p.ctrl ? "⌃" : ""}${p.alt ? "⌥" : ""}${p.shift ? "⇧" : ""}${p.mod ? "⌘" : ""}${key}`;
  return [p.ctrl && "Ctrl", p.alt && "Alt", p.shift && "Shift", key].filter(Boolean).join("+");
}

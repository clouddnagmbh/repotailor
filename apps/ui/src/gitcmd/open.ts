// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 4, strand A: opening the "Paste Git command" dialog from the repository actions, the quick
// switcher (a line `git …`) and a paste of such a line outside a text field.

import type { GitViews } from "@tailor-kit/git-ui";

import type { AppState } from "../state/app.svelte";
import GitCommandDialog from "./GitCommandDialog.svelte";
import { isGitLine } from "./model";

const bound = new WeakMap<AppState, GitViews>();

/** Called by the extension: the views the dialog opens read commands in. */
export function bindGitCommand(app: AppState, views: GitViews): void {
  if (bound.has(app)) {
    bound.set(app, views);
    return;
  }
  bound.set(app, views);
  if (typeof document === "undefined") return;
  document.addEventListener("paste", (e) => {
    const text = e.clipboardData?.getData("text/plain") ?? "";
    const t = e.target;
    const editable = t instanceof HTMLElement && (t.isContentEditable || t.closest("input, textarea, select, [contenteditable]") !== null);
    if (editable || app.dialog !== null || !isGitLine(text) || !app.activeTab) return;
    e.preventDefault();
    void openGitCommand(app, text);
  });
}

/** Shows the dialog, prefilled with `text`. */
export async function openGitCommand(app: AppState, text = ""): Promise<void> {
  const views = bound.get(app);
  const changed = await app.showDialog({
    title: "Paste Git command",
    width: 640,
    component: GitCommandDialog,
    props: { app, views, text },
  });
  if (changed === true) await app.reload();
}

/** The quick switcher's entries: "Paste Git command…" while nothing is typed; a typed line `git …` instead. */
export function gitCommandEntries(app: AppState, query: string): { id: string; label: string; detail: string; run: () => unknown }[] {
  if (!app.activeTab) return [];
  if (isGitLine(query)) return [{ id: "cmd:gitcmd-line", label: `Run “${query.trim()}”…`, detail: "Explains it first", run: () => openGitCommand(app, query.trim()) }];
  if (query.trim() !== "") return [];
  return [{ id: "cmd:gitcmd", label: "Paste Git command…", detail: "", run: () => openGitCommand(app) }];
}

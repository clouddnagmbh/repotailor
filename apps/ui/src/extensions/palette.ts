// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand B: the command palette (⌘K). The extension registers the key and the commands of
// the window that are not Git actions of an extension: every Git action of every extension is in
// the palette without this file (`palette/collect.ts` asks the host for them). The overlay mounts
// itself; the sparkle of the context bar (strand F) opens it with `openPalette(app, { only: "ai" })`.

import type { GitExtension } from "@tailor-kit/git-ui";

import { openBranchSwitcher } from "../branches";
import { openPalette, paletteFor } from "../palette";
import type { ExtensionDeps } from "./index";

const registered = new WeakSet<object>();

export function paletteExtension(deps: ExtensionDeps): GitExtension | null {
  const palette = paletteFor(deps.app, { views: deps.views, host: deps.host });
  if (registered.has(deps.app)) return null;
  registered.add(deps.app);
  const { app } = deps;
  const { regions } = app;

  regions.register("shortcut", { id: "palette", run: () => palette.toggle() });

  const has = (a: typeof app) => a.activeTab !== null;
  regions.register("palette", { id: "core-open-repository", title: "Open repository…", group: "Repositories", icon: "folder", keywords: ["folder", "add"], shortcut: "open-repository", run: (a) => void a.pick() });
  regions.register("palette", { id: "core-settings", title: "Settings", group: "Window", icon: "settings", keywords: ["preferences", "options"], shortcut: "settings", run: (a) => a.openSettings() });
  regions.register("palette", { id: "core-switch-repository", title: "Switch repository…", group: "Repositories", icon: "folder", keywords: ["tab", "recent"], shortcut: "repo-switcher", when: (a) => a.set.tabs.length > 0, run: () => dispatchKey("p") });
  regions.register("palette", { id: "core-history", title: "History", group: "Views", icon: "graph", keywords: ["graph", "commits", "log"], when: has, run: () => deps.views.open({ kind: "graph" }) });
  regions.register("palette", { id: "core-changes", title: "Changes", group: "Views", icon: "edit", keywords: ["working copy", "diff", "status"], when: has, run: () => deps.views.open({ kind: "changes" }) });
  regions.register("palette", { id: "core-search-history", title: "Search history…", group: "Views", icon: "search", keywords: ["find", "log", "commits", "author", "message"], when: has, run: () => deps.views.open({ kind: "search" }) });
  regions.register("palette", { id: "core-lost-work", title: "Lost work (reflog)", group: "Views", icon: "history", keywords: ["reflog", "recover", "undo", "restore"], when: has, run: () => deps.views.open({ kind: "reflog" }) });
  regions.register("palette", { id: "core-commit-search", title: "Find a commit…", group: "Views", icon: "commit", keywords: ["#", "sha", "message"], when: has, run: () => openPalette(app, { query: "#" }) });
  regions.register("palette", { id: "core-file-search", title: "Open a file…", group: "Views", icon: "file", keywords: ["/", "path", "browse"], when: has, run: () => openPalette(app, { query: "/" }) });
  regions.register("palette", { id: "core-create-branch", title: "Create branch…", group: "Branches", icon: "branch", keywords: ["new", "checkout -b"], when: has, run: () => openBranchSwitcher(app) });
  return null;
}

/** ⌘P is the shell's own key handler; the palette entry raises the same key press. */
function dispatchKey(key: string): void {
  const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);
  window.dispatchEvent(new KeyboardEvent("keydown", { key, metaKey: mac, ctrlKey: !mac, bubbles: true }));
}

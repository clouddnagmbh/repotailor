// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 8, strand A: what the shell itself registers into the regions (`regions.ts`) and its one
// key dispatcher. The shortcuts of the shell (back, forward, sidebar, inspector, repositories,
// settings) and its palette commands are entries like any other; the dispatcher resolves a key to
// an id of `SHORTCUTS` and runs the entry registered for it (strand B adds its own entries, it
// does not need a second line in the shell).

import { SHORTCUTS, matchShortcut } from "../shortcuts";
import type { AppState } from "../state/app.svelte";
import { appearance } from "./appearance.svelte";
import type { NavController } from "./nav-controller.svelte";
import type { Regions } from "./regions";
import type { WorkspaceState } from "./workspace.svelte";

/** Runs the entry registered for the shortcut `e` is; `true` when one handled it (the caller
 *  has prevented the default). A key nobody registered an entry for is left alone. */
export function dispatchShortcut(app: AppState, e: KeyboardEvent, mac: boolean): boolean {
  for (const def of SHORTCUTS) {
    if (!matchShortcut(e, mac, def)) continue;
    for (const entry of app.region("shortcut")) {
      if (entry.id !== def.id) continue;
      if (entry.run(app) === false) continue;
      e.preventDefault();
      return true;
    }
  }
  return false;
}

export interface ShellActions {
  nav: NavController;
  ws: WorkspaceState;
  clone: () => void;
  /** Id of the first inspector tab an add-on brought (⌘⇧A opens it); `null` without one. */
  addonTab: () => string | null;
}

/** Registers the shell's shortcut and palette entries; returns the way to remove them again. */
export function registerShell(app: AppState, a: ShellActions): () => void {
  const off: (() => void)[] = [];
  const r: Regions = app.regions;
  const look = appearance();

  off.push(
    r.register("shortcut", { id: "nav-back", run: () => (app.nav.canBack ? (void a.nav.back(), true) : false) }),
    r.register("shortcut", { id: "nav-forward", run: () => (app.nav.canForward ? (void a.nav.forward(), true) : false) }),
    r.register("shortcut", { id: "sidebar-toggle", run: () => (app.activeTab ? (app.layout.toggleSidebar(), true) : false) }),
    r.register("shortcut", { id: "inspector-toggle", run: () => (app.activeTab ? (app.layout.toggleInspector(), true) : false) }),
    r.register("shortcut", {
      id: "assistant-panel",
      run: () => {
        const tab = a.addonTab();
        if (!tab || !app.activeTab) return false;
        if (app.layout.inspectorOpen && app.layout.inspectorTab === tab) app.layout.toggleInspector();
        else app.layout.showInspector(tab);
        return true;
      },
    }),
    r.register("shortcut", { id: "open-repository", run: () => void app.pick() }),
    r.register("shortcut", { id: "repo-switcher", run: () => void a.ws.openSwitcher() }),
    r.register("shortcut", { id: "settings", run: () => a.ws.openSettings() }),
  );

  off.push(
    r.register("palette", { id: "shell-back", title: "Back", group: "View", shortcut: "nav-back", icon: "chevron-left", keywords: ["previous", "history"], when: (x) => x.nav.canBack, run: () => a.nav.back() }),
    r.register("palette", { id: "shell-forward", title: "Forward", group: "View", shortcut: "nav-forward", icon: "chevron-right", when: (x) => x.nav.canForward, run: () => a.nav.forward() }),
    r.register("palette", { id: "shell-sidebar", title: "Show or hide the sidebar", group: "View", shortcut: "sidebar-toggle", keywords: ["references", "branches"], when: (x) => x.activeTab !== null, run: (x) => x.layout.toggleSidebar() }),
    r.register("palette", { id: "shell-inspector", title: "Show or hide the inspector", group: "View", shortcut: "inspector-toggle", keywords: ["details"], when: (x) => x.activeTab !== null, run: (x) => x.layout.toggleInspector() }),
    r.register("palette", { id: "shell-theme-light", title: "Theme: light", group: "Appearance", keywords: ["appearance", "color"], icon: "sun", run: () => look.setTheme("light") }),
    r.register("palette", { id: "shell-theme-dark", title: "Theme: dark", group: "Appearance", keywords: ["appearance", "color"], icon: "moon", run: () => look.setTheme("dark") }),
    r.register("palette", { id: "shell-theme-system", title: "Theme: follow the system", group: "Appearance", keywords: ["appearance", "color"], icon: "monitor", run: () => look.setTheme("system") }),
    r.register("palette", { id: "shell-density-compact", title: "Density: compact", group: "Appearance", keywords: ["rows", "spacing"], run: () => look.setDensity("compact") }),
    r.register("palette", { id: "shell-density-comfortable", title: "Density: comfortable", group: "Appearance", keywords: ["rows", "spacing"], run: () => look.setDensity("comfortable") }),
    r.register("palette", { id: "shell-open", title: "Open repository…", group: "Repository", shortcut: "open-repository", icon: "folder-open", run: () => app.pick() }),
    r.register("palette", { id: "shell-clone", title: "Clone repository…", group: "Repository", icon: "pull", run: () => a.clone() }),
    r.register("palette", { id: "shell-init", title: "Create repository…", group: "Repository", icon: "add", run: () => a.ws.init() }),
    r.register("palette", { id: "shell-settings", title: "Settings", group: "App", shortcut: "settings", icon: "settings", run: () => a.ws.openSettings() }),
  );

  return () => {
    for (const f of off.reverse()) f();
  };
}

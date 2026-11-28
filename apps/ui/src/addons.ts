// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// What another distribution hands `startApp` (wave 5): more Git extensions, settings pages,
// sources of rebase plans and panels for the right-hand side. Without add-ons nothing of this is
// visible: no panel button, no suggestion buttons, no shortcut.

import type { GitExtension } from "@tailor-kit/git-ui";
import type { Component } from "svelte";

import type { ExtensionDeps } from "./extensions";
import type { RebasePlanSource } from "./rebase/source";
import type { SettingsPage } from "./settings/pages";
import type { AppState } from "./state/app.svelte";

/** A panel in the collapsible right-hand bar: one tab per panel. */
export interface AssistantPanel {
  /** Unique among the panels. */
  id: string;
  title: string;
  /** A semantic icon name of the kit (`Icon`); unknown names get its fallback. */
  icon: string;
  component: Component<{ app: AppState }>;
}

export interface AppAddons {
  /** Git extensions, called after the app's own; an id the app or another add-on uses already is an error. */
  extensions?(deps: ExtensionDeps): GitExtension[];
  /** Appended after the app's own settings pages. */
  settingsPages?: SettingsPage[];
  /** Offered as "Suggest: <title>" in the rebase editor. */
  rebasePlanSources?: RebasePlanSource[];
  panels?: AssistantPanel[];
  /** Small items in the status bar, after the app's own; none: nothing is added. */
  statusItems?: StatusItem[];
}

/** One item an add-on shows in the status bar (a short text, a small indicator). */
export interface StatusItem {
  /** Unique among the status items. */
  id: string;
  component: Component<{ app: AppState }>;
}

/** Throws if an id occurs twice in `ids`, naming what it is. */
export function assertUnique(what: string, ids: readonly string[]): void {
  const seen = new Set<string>();
  for (const id of ids) {
    if (seen.has(id)) throw new Error(`Add-on conflict: the ${what} id “${id}” is used twice.`);
    seen.add(id);
  }
}

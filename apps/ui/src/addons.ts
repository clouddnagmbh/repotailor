// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// What another distribution hands `startApp` (wave 5): more Git extensions, settings pages,
// sources of rebase plans and panels for the right-hand side. Without add-ons nothing of this is
// visible: no panel button, no suggestion buttons, no shortcut.

import type { GitExtension } from "@tailor-kit/git-ui";
import type { Component } from "svelte";

import type { ExtensionDeps } from "./extensions";
import type { RebasePlanSource } from "./rebase/source";
import type { SettingsPage } from "./settings/pages";
import type { InspectorTab, PaletteCommand, ToolbarItem } from "./shell/regions";
import type { AppState } from "./state/app.svelte";

/** A panel of the right-hand side: one tab of the inspector per panel (a bar of its own before wave 8). */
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
  /** Tabs of the inspector since wave 8 (`inspectorTabs` is the same thing in the new words; a
   *  panel keeps its wave-5 shape). The inspector is shown only when a tab or its own content exists. */
  panels?: AssistantPanel[];
  /** Items of the context bar (wave 8); none: nothing is added. */
  toolbarItems?: ToolbarItem[];
  /** More tabs of the inspector (wave 8), after the panels; none: nothing is added. */
  inspectorTabs?: InspectorTab[];
  /** Commands of the command palette that are not Git actions (wave 8); the Git actions of every
   *  extension are in the palette anyway. None: nothing is added. */
  paletteCommands?: PaletteCommand[];
  /** Small items in the status bar, after the app's own; none: nothing is added. */
  statusItems?: StatusItem[];
  /** Notes shown under a conflicted file in the merge view's list ("Resolve conflicts"); none: nothing is added. */
  conflictBanners?: ConflictBanner[];
}

/** What a banner says about one conflicted file: a short text and up to two buttons. */
export interface ConflictBannerContent {
  text: string;
  /** `info` (default) or `warning`. */
  tone?: "info" | "warning";
  actions?: { label: string; run: () => unknown }[];
}

/** A source of notes for conflicted files, called for each file of the merge view. It answers
 *  `null` for a file it has nothing to say about; a failure or a slow answer never blocks the
 *  view (the note is simply not shown). */
export interface ConflictBanner {
  /** Unique among the conflict banners. */
  id: string;
  banner(app: AppState, path: string): ConflictBannerContent | null | Promise<ConflictBannerContent | null>;
}

/** The banners of every source for `path`, in the order of the sources; failed ones are left out. */
export async function conflictBannersFor(
  sources: readonly ConflictBanner[],
  app: AppState,
  path: string,
): Promise<{ id: string; content: ConflictBannerContent }[]> {
  const out = await Promise.all(
    sources.map(async (s) => {
      try {
        const content = await s.banner(app, path);
        return content ? { id: s.id, content } : null;
      } catch (e) {
        console.warn(`conflict banner ${s.id} failed:`, e);
        return null;
      }
    }),
  );
  return out.filter((x) => x !== null);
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

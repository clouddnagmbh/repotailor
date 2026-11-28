// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The pages of the settings view, one per strand that has settings. Strand C builds the view and
// the menu entry that show them; strands A, D and E of wave 1, A and E of wave 2, B, F, G and H of
// wave 3 D and E of wave 4 and A and C of wave 7 and A of wave 8 each own their page file and nothing else here. A page is `null` until its strand lands, and the view hides it.

import type { Component } from "svelte";

import type { Backend } from "../commands/backend";
import { page as ai } from "./ai";
import { page as appearance } from "./appearance";
import { page as hooks } from "./hooks";
import { page as hosts } from "./hosts";
import { page as keys } from "./keys";
import { page as parking } from "./parking";
import { page as plugins } from "./plugins";
import { page as profiles } from "./profiles";
import { page as protectedBranches } from "./protected";
import { page as signing } from "./signing";
import { page as ssh } from "./ssh";
import { page as sync } from "./sync";
import { page as team } from "./team";
import { page as terminal } from "./terminal";
import { page as timemachine } from "./timemachine";

export interface SettingsPage {
  /** Stable, used in the URL hash and by tests (`ssh`, `signing`, `profiles`). */
  id: string;
  title: string;
  component: Component<{ backend: Backend }>;
}

let override: SettingsPage[] | null = null;

/** Replaces the list of pages (the browser harness shows the view without any page with it);
 *  `null` restores the real list. */
export function overrideSettingsPages(pages: SettingsPage[] | null): void {
  override = pages;
}

export function settingsPages(): SettingsPage[] {
  if (override) return override;
  return [
    sync,
    ssh,
    signing,
    profiles,
    timemachine,
    parking,
    protectedBranches,
    hooks,
    plugins,
    hosts,
    team,
    ai,
    terminal,
    keys,
    appearance,
  ].filter(
    (p): p is SettingsPage => p !== null,
  );
}

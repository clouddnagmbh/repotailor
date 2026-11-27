// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// The pages of the settings view, one per strand that has settings. Strand C builds the view and
// the menu entry that show them; strands A, D and E of wave 1 and A and E of wave 2 each own their
// page file and nothing else here. A page is `null` until its strand lands, and the view hides it.

import type { Component } from "svelte";

import type { Backend } from "../commands/backend";
import { page as parking } from "./parking";
import { page as profiles } from "./profiles";
import { page as signing } from "./signing";
import { page as ssh } from "./ssh";
import { page as sync } from "./sync";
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
  return [sync, ssh, signing, profiles, timemachine, parking].filter((p): p is SettingsPage => p !== null);
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// The pages of the settings view, one per strand that has settings. Strand C builds the view and
// the menu entry that show them; strands A, D and E each own their page file and nothing else
// here. A page is `null` until its strand lands, and the view hides it.

import type { Component } from "svelte";

import type { Backend } from "../commands/backend";
import { page as profiles } from "./profiles";
import { page as signing } from "./signing";
import { page as ssh } from "./ssh";

export interface SettingsPage {
  /** Stable, used in the URL hash and by tests (`ssh`, `signing`, `profiles`). */
  id: string;
  title: string;
  component: Component<{ backend: Backend }>;
}

export function settingsPages(): SettingsPage[] {
  return [ssh, signing, profiles].filter((p): p is SettingsPage => p !== null);
}

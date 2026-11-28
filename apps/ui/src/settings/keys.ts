// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 7, strand C: the settings page "Keys (Vim keys, off by default)".

import KeysSettingsPage from "./KeysSettingsPage.svelte";
import type { SettingsPage } from "./pages";

export const page: SettingsPage | null = { id: "keys", title: "Keyboard", component: KeysSettingsPage };

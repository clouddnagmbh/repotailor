// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand G: the settings page for the installed plugins (on/off, install a `.wasm`, remove).

import PluginsPage from "./PluginsPage.svelte";
import type { SettingsPage } from "./pages";

export const page: SettingsPage | null = { id: "plugins", title: "Plugins", component: PluginsPage };

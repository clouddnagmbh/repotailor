// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand C: the settings page for `sync` (background fetch).

import SyncSettingsPage from "./SyncSettingsPage.svelte";
import type { SettingsPage } from "./pages";

export const page: SettingsPage | null = { id: "sync", title: "Synchronisation", component: SyncSettingsPage };

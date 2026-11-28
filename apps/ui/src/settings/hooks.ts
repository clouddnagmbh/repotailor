// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand F: the settings page for hooks (where they come from, the shell on Windows) and the external diff and merge
// tools.

import Page from "./HooksPage.svelte";
import type { SettingsPage } from "./pages";

export const page: SettingsPage | null = { id: "hooks", title: "Hooks and tools", component: Page };

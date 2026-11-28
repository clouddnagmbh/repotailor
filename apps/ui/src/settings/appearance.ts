// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand A: the settings page "Appearance" (light, dark or system; density).

import Page from "./AppearancePage.svelte";
import type { SettingsPage } from "./pages";

export const page: SettingsPage | null = { id: "appearance", title: "Appearance", component: Page };

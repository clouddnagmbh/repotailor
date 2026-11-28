// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 4, strand E: the settings page "AI" (the kit's settings dialog: providers, profiles, keys in
// the keychain, the preview mode; the opt-out for the active repository).

import AiSettingsPage from "./AiSettingsPage.svelte";
import type { SettingsPage } from "./pages";

export const page: SettingsPage | null = { id: "ai", title: "AI", component: AiSettingsPage };

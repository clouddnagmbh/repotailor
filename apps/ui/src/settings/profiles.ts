// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand E: the settings page for `profiles`.

import type { SettingsPage } from "./pages";
import ProfilesPage from "./ProfilesPage.svelte";

export const page: SettingsPage | null = { id: "profiles", title: "Profiles", component: ProfilesPage };

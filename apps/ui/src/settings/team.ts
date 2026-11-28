// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 4, strand D: the settings page "Team rules" (the rules of `.repotailor.yml` in force, its
// problems with their lines, trusting its hooks, creating the file).

import TeamRulesPage from "../team/TeamRulesPage.svelte";
import type { SettingsPage } from "./pages";

export const page: SettingsPage | null = { id: "team", title: "Team rules", component: TeamRulesPage };

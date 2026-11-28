// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand A: the settings page for `ssh` (keys, agent, known hosts; `ssh.svelte`).

import Page from "./ssh.svelte";
import type { SettingsPage } from "./pages";

export const page: SettingsPage | null = { id: "ssh", title: "SSH", component: Page };

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand H: the settings page for self-hosted Git hosts (`<config>/hosts.json`) and their tokens (keychain).

import HostsSettingsPage from "./HostsSettingsPage.svelte";
import type { SettingsPage } from "./pages";

export const page: SettingsPage | null = { id: "hosts", title: "Git hosts", component: HostsSettingsPage };

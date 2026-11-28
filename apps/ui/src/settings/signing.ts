// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand D: the settings page for `signing` (`signing.svelte`): signature formats, GPG keys,
// allowed signers.

import type { SettingsPage } from "./pages";
import SigningSettings from "./signing.svelte";

export const page: SettingsPage | null = { id: "signing", title: "Signing", component: SigningSettings };

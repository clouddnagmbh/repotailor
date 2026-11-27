// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 3, strand B: the settings page for the protected branches of the repository (`.git/gittailor/config`, `[protected]`).

import ProtectedBranchesPage from "../lease/ProtectedBranchesPage.svelte";
import type { SettingsPage } from "./pages";

export const page: SettingsPage | null = { id: "protected", title: "Protected branches", component: ProtectedBranchesPage };

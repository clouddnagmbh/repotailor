// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 2, strand E: the settings page for switching branches without a stash (on/off), per
// repository (`.git/repotailor/config`).

import ParkingSettingsPage from "./ParkingSettingsPage.svelte";
import type { SettingsPage } from "./pages";

export const page: SettingsPage | null = { id: "parking", title: "Switching branches", component: ParkingSettingsPage };

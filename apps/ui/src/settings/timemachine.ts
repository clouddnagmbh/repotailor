// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 2, strand A: the settings page for the time machine (interval, retention, size limit, on/off), per repository
// (`.git/repotailor/config`).

import TimeMachineSettingsPage from "../timemachine/TimeMachineSettingsPage.svelte";
import type { SettingsPage } from "./pages";

export const page: SettingsPage | null = { id: "timemachine", title: "Time machine", component: TimeMachineSettingsPage };

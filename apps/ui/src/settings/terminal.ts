// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 7, strand A: the settings page "Terminal (off by default; the shell; the size of the font)".

import Page from "../terminal/TerminalSettingsPage.svelte";
import type { SettingsPage } from "./pages";

export const page: SettingsPage | null = { id: "terminal", title: "Terminal", component: Page };

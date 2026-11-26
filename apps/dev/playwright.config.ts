// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "e2e",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? "github" : "list",
  use: {
    baseURL: "http://127.0.0.1:5180",
    // The installed Chrome, like RequestTailor: no browser download in CI or on a laptop.
    channel: "chrome",
  },
  webServer: {
    command: "npm run dev",
    url: "http://127.0.0.1:5180",
    reuseExistingServer: !process.env.CI,
  },
});

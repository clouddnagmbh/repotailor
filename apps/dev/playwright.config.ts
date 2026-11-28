// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { defineConfig } from "@playwright/test";

// Several worktrees may run the suite at once: RPT_DEV_PORT moves the dev server.
const port = Number(process.env.RPT_DEV_PORT ?? 5180);

export default defineConfig({
  testDir: "e2e",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? "github" : "list",
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    // The installed Chrome, like RequestTailor: no browser download in CI or on a laptop.
    channel: "chrome",
  },
  webServer: {
    command: `npx vite --host 127.0.0.1 --port ${port} --strictPort`,
    url: `http://127.0.0.1:${port}`,
    reuseExistingServer: !process.env.CI,
  },
});

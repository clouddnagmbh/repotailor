// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Playwright against the real Tauri shell (gate point G-11). Separate from `playwright.config.ts`,
// which runs the browser harness on the mock. See `e2e-tauri/git-views.tauri.spec.ts` for how the
// app is driven and why this runs on Windows only.

import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "e2e-tauri",
  // One app instance, one debugging port: the tests share it and run in order.
  workers: 1,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? "github" : "list",
  timeout: 60_000,
});

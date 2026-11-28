// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// `palette_open` and `branch_switcher` (perf/README.md), run by `scripts/perf/branch-switcher.mjs`:
// `npx playwright test -c e2e-perf/palette.perf.config.ts` (in apps/dev). One worker, nothing else
// competes for the CPU. Not part of `npm run e2e`. Port: RPT_PERF_PALETTE_PORT (default 48416).

import { fileURLToPath } from "node:url";

import { defineConfig } from "@playwright/test";

const PORT = Number(process.env.RPT_PERF_PALETTE_PORT ?? 48416);
const devRoot = fileURLToPath(new URL("..", import.meta.url));

export default defineConfig({
  testDir: ".",
  testMatch: "palette.measure.ts",
  workers: 1,
  fullyParallel: false,
  reporter: "list",
  timeout: 300_000,
  use: { baseURL: `http://127.0.0.1:${PORT}`, channel: "chrome", headless: true, viewport: { width: 1440, height: 900 } },
  webServer: {
    command: `npx vite --host 127.0.0.1 --port ${PORT} --strictPort`,
    cwd: devRoot,
    url: `http://127.0.0.1:${PORT}`,
    reuseExistingServer: false,
    timeout: 60_000,
  },
});

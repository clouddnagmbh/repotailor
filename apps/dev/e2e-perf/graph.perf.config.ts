// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The view part of `git_graph_large` and `git_graph_frame` (perf/README.md), run by
// `scripts/perf/run.mjs --only graph-view` (scripts/perf/graph-view.mjs):
// `npx playwright test -c e2e-perf/graph.perf.config.ts` (in apps/dev). The mock backend with the kit's synthetic
// history (`?graph=<n>`), so it measures the view, not Git. One worker, nothing else competes for
// the CPU. Not part of `npm run e2e`. Port: RPT_PERF_GRAPH_PORT (Vite, default 48414).

import { fileURLToPath } from "node:url";

import { defineConfig } from "@playwright/test";

const PORT = Number(process.env.RPT_PERF_GRAPH_PORT ?? 48414);
const devRoot = fileURLToPath(new URL("..", import.meta.url));

export default defineConfig({
  testDir: ".",
  testMatch: "graph.measure.ts",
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

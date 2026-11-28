// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [svelte()],
  test: { include: ["src/**/*.test.ts"] },
});

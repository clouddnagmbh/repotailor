// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: { host: "127.0.0.1", port: 5180, strictPort: true },
});

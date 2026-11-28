// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Frontend of the desktop app. `tauri dev` starts this on 127.0.0.1:1430 (tauri.conf.json
// `devUrl`; RequestTailor uses 1420, so both can run side by side); `tauri build` embeds `dist/`.

import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  build: { target: "es2022", outDir: "dist", emptyOutDir: true },
  server: { host: "127.0.0.1", port: 1430, strictPort: true },
});

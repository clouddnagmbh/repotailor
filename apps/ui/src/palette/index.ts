// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

import type { AppState } from "../state/app.svelte";
import CommandPaletteView from "./CommandPalette.svelte";
import { Palette, type PaletteDeps } from "./controller.svelte";
import { mountOverlay } from "./mount";

const palettes = new WeakMap<AppState, Palette>();

/** The palette of this window; the first call mounts its overlay. A remounted shell hands in its
 *  new views and host, the palette keeps its state. */
export function paletteFor(app: AppState, deps: PaletteDeps): Palette {
  let p = palettes.get(app);
  if (p) {
    p.bind(deps);
    return p;
  }
  p = new Palette(app, deps);
  palettes.set(app, p);
  mountOverlay(CommandPaletteView, { ctl: p });
  return p;
}

/** Opens the palette; `only: "ai"` lists just the AI actions (what the sparkle of the context
 *  bar asks for). A no-op before the window built its palette. */
export function openPalette(app: AppState, options: { query?: string; only?: "ai" } = {}): void {
  palettes.get(app)?.show(options);
}

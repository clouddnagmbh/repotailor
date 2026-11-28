// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand A: light, dark or system, and the density of lists. Both are per-viewer
// conveniences (`localStorage`, guarded), applied as `data-theme` and `data-density` on <html>
// (the kit's tokens read them). Nothing here is sent anywhere or written to a repository.

export type ThemeChoice = "system" | "light" | "dark";
export type DensityChoice = "compact" | "comfortable";

export const APPEARANCE_KEY = "repotailor.appearance";

const isTheme = (v: unknown): v is ThemeChoice => v === "system" || v === "light" || v === "dark";
const isDensity = (v: unknown): v is DensityChoice => v === "compact" || v === "comfortable";

export class Appearance {
  theme = $state<ThemeChoice>("system");
  density = $state<DensityChoice>("compact");

  constructor(private readonly root: HTMLElement | undefined = globalThis.document?.documentElement) {
    try {
      const raw = JSON.parse(localStorage.getItem(APPEARANCE_KEY) ?? "{}") as { theme?: unknown; density?: unknown };
      if (isTheme(raw.theme)) this.theme = raw.theme;
      if (isDensity(raw.density)) this.density = raw.density;
    } catch {
      // Defaults.
    }
    this.apply();
  }

  setTheme(theme: ThemeChoice): void {
    this.theme = theme;
    this.#store();
    this.apply();
  }

  setDensity(density: DensityChoice): void {
    this.density = density;
    this.#store();
    this.apply();
  }

  /** What is shown now (the OS decides while the choice is "system"). */
  effective(): "light" | "dark" {
    if (this.theme !== "system") return this.theme;
    return globalThis.matchMedia?.("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  }

  apply(): void {
    const root = this.root;
    if (!root) return;
    if (this.theme === "system") root.removeAttribute("data-theme");
    else root.setAttribute("data-theme", this.theme);
    root.setAttribute("data-density", this.density);
  }

  #store(): void {
    try {
      localStorage.setItem(APPEARANCE_KEY, JSON.stringify({ theme: this.theme, density: this.density }));
    } catch {
      // Not remembered, still applied.
    }
  }
}

let shared: Appearance | null = null;

/** The one appearance of the window. */
export function appearance(): Appearance {
  shared ??= new Appearance();
  return shared;
}

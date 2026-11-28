<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Settings "Appearance" (wave 8, strand A): light, dark or follow the system, and how dense
     the lists are. Both are remembered in this window's storage and applied at once. -->
<script lang="ts">
  import { SegmentedControl } from "@tailor-kit/ui";

  import type { Backend } from "../commands/backend";
  import { appearance, type DensityChoice, type ThemeChoice } from "../shell/appearance.svelte";

  // The page takes the backend like every page; appearance is a per-window choice and needs none.
  let { backend: _backend }: { backend: Backend } = $props();

  const look = appearance();
  const themes = [
    { value: "system", label: "System", icon: "monitor", testid: "theme-system" },
    { value: "light", label: "Light", icon: "sun", testid: "theme-light" },
    { value: "dark", label: "Dark", icon: "moon", testid: "theme-dark" },
  ];
  const densities = [
    { value: "compact", label: "Compact", testid: "density-compact" },
    { value: "comfortable", label: "Comfortable", testid: "density-comfortable" },
  ];
</script>

<section data-testid="settings-appearance">
  <h2>Appearance</h2>

  <div class="field">
    <span class="label" id="theme-label">Theme</span>
    <SegmentedControl label="Theme" value={look.theme} options={themes} onchange={(v) => look.setTheme(v as ThemeChoice)} />
    <p class="hint">“System” follows the light or dark setting of your computer. You can also switch it in the command palette.</p>
  </div>

  <div class="field">
    <span class="label" id="density-label">Density</span>
    <SegmentedControl label="Density" value={look.density} options={densities} onchange={(v) => look.setDensity(v as DensityChoice)} />
    <p class="hint">Compact fits more rows on the screen, comfortable gives each row more room.</p>
  </div>

  <div class="sample" aria-hidden="true">
    <div class="row">main</div>
    <div class="row selected">feature/login</div>
    <div class="row">release/1.0</div>
  </div>
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-6);
    max-width: 520px;
  }
  h2 {
    margin: 0;
    font: var(--rt-font-title);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
    align-items: flex-start;
  }
  .label {
    font: var(--rt-font-body);
    font-weight: var(--rt-weight-medium);
  }
  .hint {
    margin: 0;
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
  }
  .sample {
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-lg);
    background: var(--rt-bg-panel);
    padding: var(--rt-space-3);
  }
  .row {
    height: var(--rt-row-h);
    display: flex;
    align-items: center;
    padding: 0 var(--rt-space-4);
    border-radius: var(--rt-radius-md);
    font: var(--rt-font-body);
  }
  .row.selected {
    background: var(--rt-bg-selected);
  }
</style>

<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<!-- Harness only: draws the left items of the `toolbar` region where the shell has no context bar
     yet (wave 8, strand A builds it). `main.ts` mounts it only when the page has no
     `[data-testid="context-bar"]`, so it disappears with the real bar. Never shipped. -->
<script lang="ts">
  import type { AppState } from "@gittailor/ui";

  let { app }: { app: AppState } = $props();
  const items = $derived(app.regions.entries("toolbar", app).filter((e) => e.placement === "left"));
</script>

{#if items.length > 0}
  <div class="shim" data-testid="toolbar-shim">
    {#each items as item (item.id)}
      <item.component {app} />
    {/each}
  </div>
{/if}

<style>
  .shim {
    position: fixed;
    top: 44px;
    left: 280px;
    z-index: 30;
    display: flex;
    gap: 6px;
    align-items: center;
    padding: 2px 6px;
    background: var(--rt-bg-panel);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md, 6px);
  }
</style>

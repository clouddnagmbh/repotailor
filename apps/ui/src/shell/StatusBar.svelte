<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<script lang="ts">
  import type { AppState } from "../state/app.svelte";
  import BackHint from "../back/BackHint.svelte";
  import LfsStatus from "../lfs/LfsStatus.svelte";
  import TerminalStatus from "../terminal/TerminalStatus.svelte";
  import UndoHint from "../undo/UndoHint.svelte";

  let { app }: { app: AppState } = $props();
</script>

<footer class="status">
  {#if app.error}
    <span class="error" role="alert">{app.error}</span>
  {:else if app.activeTab}
    <span>{app.activeTab.location}</span>
  {:else}
    <span>No repository open</span>
  {/if}
  <!-- Wave 2, strand B: "Undo" for a few seconds after each operation, and the shortcuts. -->
  <UndoHint {app} />
  <!-- Wave 8: "Back to <branch>" after a switch. -->
  <BackHint {app} />
  <!-- Wave 3, strand E: a running LFS transfer. -->
  <LfsStatus {app} />
  <!-- Wave 7, strand A: the entry of the built-in terminal (only when it is switched on). -->
  <TerminalStatus {app} />
  <!-- Wave 6 follow-up: the status items of add-ons; nothing is rendered without any. -->
  {#each app.addons.statusItems ?? [] as item (item.id)}
    <span class="addon-item" data-testid="status-item-{item.id}"><item.component {app} /></span>
  {/each}
  {#if app.backend.kind === "mock"}
    <span class="kind">mock backend</span>
  {/if}
</footer>

<style>
  .status {
    display: flex;
    justify-content: space-between;
    gap: var(--rt-space-5);
    padding: 2px var(--rt-space-5);
    border-top: 1px solid var(--rt-border);
    background: var(--rt-bg-panel);
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
    min-height: 22px;
  }
  .error {
    color: var(--rt-danger);
  }
  .addon-item {
    display: inline-flex;
    align-items: center;
  }
  .kind {
    font-family: var(--rt-font-mono);
  }
</style>

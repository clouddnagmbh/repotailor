<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<script lang="ts">
  import type { AppState } from "../state/app.svelte";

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
  .kind {
    font-family: var(--rt-font-mono);
  }
</style>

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
    gap: var(--gt-space-3);
    padding: 2px var(--gt-space-3);
    border-top: 1px solid var(--gt-border);
    background: var(--gt-bg-subtle);
    color: var(--gt-text-muted);
    font-size: var(--gt-size-small);
    min-height: 22px;
  }
  .error {
    color: var(--gt-danger);
  }
  .kind {
    font-family: var(--gt-font-mono);
  }
</style>

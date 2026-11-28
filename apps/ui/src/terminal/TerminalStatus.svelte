<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The status bar entry of the built-in terminal; nothing while it is switched off. -->
<script lang="ts">
  import type { AppState } from "../state/app.svelte";
  import { terminalSettings, terminalStore } from "./terminal-state.svelte";

  let { app }: { app: AppState } = $props();
  // svelte-ignore state_referenced_locally
  const store = terminalStore(app);
</script>

{#if terminalSettings.enabled && app.activeTab}
  <button
    class="entry"
    data-testid="terminal-status"
    aria-pressed={store.open}
    title="Terminal (Ctrl+`)"
    onclick={() => void store.toggle()}
  >
    Terminal{store.mine.length > 0 ? ` (${store.mine.length})` : ""}
  </button>
{/if}

<style>
  .entry {
    font: inherit;
    color: inherit;
    background: none;
    border: none;
    padding: 0 var(--rt-space-3);
    cursor: pointer;
  }
  .entry[aria-pressed="true"] {
    color: var(--rt-fg);
    font-weight: 600;
  }
</style>

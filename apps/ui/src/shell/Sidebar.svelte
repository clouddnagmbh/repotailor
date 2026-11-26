<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<script lang="ts">
  import GitPanel from "@tailor-kit/git-ui/GitPanel.svelte";

  import type { RepoTab } from "../commands/types";
  import type { AppState } from "../state/app.svelte";

  let { app, tab }: { app: AppState; tab: RepoTab } = $props();
</script>

<nav class="sidebar" aria-label="Repository">
  <header>
    <strong>{tab.name}</strong>
    <span class="location">{tab.location}</span>
  </header>
  <!-- A clone made in the panel opens like any folder; `key` re-reads the panel per repository. -->
  {#key tab.id}
    <GitPanel onopen={(info) => app.open(info.location)} />
  {/key}
</nav>

<style>
  .sidebar {
    background: var(--rt-bg-panel);
    border-right: 1px solid var(--rt-border);
    overflow-y: auto;
    padding: var(--rt-space-4) 0;
  }
  header {
    display: flex;
    flex-direction: column;
    padding: 0 var(--rt-space-5) var(--rt-space-4);
  }
  .location {
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>

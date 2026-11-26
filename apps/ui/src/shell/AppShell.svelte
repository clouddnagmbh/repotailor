<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<script lang="ts">
  import type { AppState } from "../state/app.svelte";
  import RepoTabs from "./RepoTabs.svelte";
  import Sidebar from "./Sidebar.svelte";
  import StatusBar from "./StatusBar.svelte";

  let { app }: { app: AppState } = $props();

  const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);

  // Shortcuts of the shell: ⌘O / Ctrl+O opens, ⌘1…9 / Ctrl+1…9 picks a tab, Ctrl+Tab and
  // Ctrl+Shift+Tab cycle. The command palette (⌘P) arrives with packages/shell (strand K4).
  function keydown(e: KeyboardEvent) {
    const mod = mac ? e.metaKey : e.ctrlKey;
    if (mod && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "o") {
      e.preventDefault();
      void app.pick();
    } else if (mod && /^[1-9]$/.test(e.key)) {
      const tab = app.set.tabs[Number(e.key) - 1];
      if (tab) {
        e.preventDefault();
        void app.activate(tab.id);
      }
    } else if (e.ctrlKey && e.key === "Tab") {
      e.preventDefault();
      void app.cycle(e.shiftKey ? -1 : 1);
    }
  }
</script>

<svelte:window onkeydown={keydown} />

<div class="shell">
  <RepoTabs {app} />
  {#if app.activeTab}
    <div class="body">
      <Sidebar tab={app.activeTab} />
      <main data-testid="repository-view" aria-label={app.activeTab.name}>
        <h1>{app.activeTab.name}</h1>
        <p class="muted">Graph, changes, files and blame appear here once the Git core of tailor-kit is connected.</p>
      </main>
    </div>
  {:else if app.ready}
    <main class="empty" data-testid="empty-state">
      <h1>No repository open</h1>
      <p class="muted">Open a folder inside a Git working tree.</p>
      <button class="primary" onclick={app.pick}>Open repository</button>
      <p class="muted hint">{mac ? "⌘O" : "Ctrl+O"}</p>
    </main>
  {:else}
    <main class="empty" aria-busy="true"></main>
  {/if}
  <StatusBar {app} />
</div>

<style>
  .shell {
    display: grid;
    grid-template-rows: auto 1fr auto;
    height: 100%;
  }
  .body {
    display: grid;
    grid-template-columns: 240px 1fr;
    min-height: 0;
  }
  main {
    padding: var(--gt-space-4);
    overflow: auto;
  }
  h1 {
    margin: 0 0 var(--gt-space-2);
    font-size: 16px;
  }
  .muted {
    color: var(--gt-text-muted);
    margin: 0 0 var(--gt-space-3);
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
  }
  .primary {
    background: var(--gt-accent);
    color: var(--gt-accent-text);
    border: none;
    border-radius: var(--gt-radius);
    padding: var(--gt-space-2) var(--gt-space-4);
    font-weight: 600;
  }
  .hint {
    margin-top: var(--gt-space-2);
    font-size: var(--gt-size-small);
  }
</style>

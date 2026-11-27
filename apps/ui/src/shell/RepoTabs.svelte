<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<script lang="ts">
  import type { AppState } from "../state/app.svelte";
  import { summaryText, summarySentence, type WorkspaceState } from "./workspace.svelte";

  let { app, ws, onclone }: { app: AppState; ws: WorkspaceState; onclone: () => void } = $props();

  /** The tab being dragged, for reordering. */
  let dragging = $state<string | null>(null);

  function drop(event: DragEvent, to: number) {
    event.preventDefault();
    const id = dragging;
    dragging = null;
    if (id !== null) void app.reorder(id, to);
  }
</script>

<div class="bar">
  <div class="tabs" role="tablist" aria-label="Repositories">
    {#each app.set.tabs as tab, i (tab.id)}
      <div
        class="tab"
        class:active={tab.id === app.set.active}
        role="presentation"
        draggable="true"
        ondragstart={(e) => {
          dragging = tab.id;
          e.dataTransfer?.setData("text/plain", tab.id);
        }}
        ondragover={(e) => e.preventDefault()}
        ondrop={(e) => drop(e, i)}
        ondragend={() => (dragging = null)}
      >
        <button
          class="label"
          role="tab"
          aria-selected={tab.id === app.set.active}
          title={`${tab.location}${ws.summaries[tab.id] ? `\n${summarySentence(ws.summaries[tab.id])}` : ""}`}
          aria-describedby={ws.summaries[tab.id] ? `tab-summary-${i}` : undefined}
          onclick={() => app.activate(tab.id)}
        >
          {#if tab.linked}<span class="linked" aria-label="worktree">⑂</span>{/if}
          {tab.name}
        </button>
        {#if ws.summaries[tab.id]}
          <span class="summary" id="tab-summary-{i}" data-testid="tab-summary" aria-label={summarySentence(ws.summaries[tab.id])}>{summaryText(ws.summaries[tab.id])}</span>
        {/if}
        {#if ws.issues[tab.id]}
          <span class="issue" data-testid="tab-fetch-issue" role="img" aria-label="Could not check the remote" title={ws.issues[tab.id]}>!</span>
        {/if}
        <button class="close" aria-label={`Close ${tab.name}`} title="Close" onclick={() => app.close(tab.id)}>×</button>
      </div>
    {/each}
  </div>
  <button class="open" aria-label="Open repository" title="Open repository (⌘O / Ctrl+O)" onclick={app.pick}>+</button>
  <span class="spacer"></span>
  <button class="open" aria-label="Clone repository" title="Clone repository" onclick={onclone}>⇣</button>
  <button class="open" aria-label="Settings" title="Settings (⌘, / Ctrl+,)" onclick={ws.openSettings}>⚙</button>
</div>

<style>
  .bar {
    display: flex;
    align-items: stretch;
    gap: var(--rt-space-2);
    padding: var(--rt-space-2) var(--rt-space-4) 0;
    background: var(--rt-bg-panel);
    border-bottom: 1px solid var(--rt-border);
    min-height: 34px;
  }
  .tabs {
    display: flex;
    gap: 2px;
    overflow-x: auto;
    min-width: 0;
  }
  .tab {
    display: flex;
    align-items: center;
    border: 1px solid transparent;
    border-bottom: none;
    border-radius: var(--rt-radius-md) var(--rt-radius-md) 0 0;
    max-width: 220px;
  }
  .tab.active {
    background: var(--rt-bg);
    border-color: var(--rt-border);
    box-shadow: inset 0 2px 0 var(--rt-accent-solid);
  }
  .tab:not(.active):hover {
    background: var(--rt-bg-hover);
  }
  .label {
    border: none;
    background: none;
    padding: var(--rt-space-2) var(--rt-space-2) var(--rt-space-2) var(--rt-space-5);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: default;
  }
  .summary {
    margin-right: var(--rt-space-2);
    color: var(--rt-fg-muted);
    font-family: var(--rt-font-mono);
    font-size: var(--rt-text-small);
  }
  .issue {
    margin-right: var(--rt-space-2);
    color: var(--rt-warning, var(--rt-fg-muted));
    font-weight: 700;
  }
  .spacer {
    flex: 1;
  }
  .linked {
    color: var(--rt-fg-muted);
    margin-right: 2px;
  }
  .close,
  .open {
    border: none;
    background: none;
    color: var(--rt-fg-muted);
    border-radius: var(--rt-radius-md);
    width: 22px;
    height: 22px;
    align-self: center;
    line-height: 1;
  }
  .close {
    margin-right: var(--rt-space-2);
  }
  .close:hover,
  .open:hover {
    background: var(--rt-bg-hover);
    color: var(--rt-fg);
  }
  .open {
    font-size: 16px;
  }
</style>

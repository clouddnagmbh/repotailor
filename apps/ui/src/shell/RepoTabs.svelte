<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<script lang="ts">
  import type { AppState } from "../state/app.svelte";

  let { app }: { app: AppState } = $props();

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
          title={tab.location}
          onclick={() => app.activate(tab.id)}
        >
          {#if tab.linked}<span class="linked" aria-label="worktree">⑂</span>{/if}
          {tab.name}
        </button>
        <button class="close" aria-label={`Close ${tab.name}`} title="Close" onclick={() => app.close(tab.id)}>×</button>
      </div>
    {/each}
  </div>
  <button class="open" aria-label="Open repository" title="Open repository (⌘O / Ctrl+O)" onclick={app.pick}>+</button>
</div>

<style>
  .bar {
    display: flex;
    align-items: stretch;
    gap: var(--gt-space-1);
    padding: var(--gt-space-1) var(--gt-space-2) 0;
    background: var(--gt-bg-subtle);
    border-bottom: 1px solid var(--gt-border);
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
    border-radius: var(--gt-radius) var(--gt-radius) 0 0;
    max-width: 220px;
  }
  .tab.active {
    background: var(--gt-bg);
    border-color: var(--gt-border);
    box-shadow: inset 0 2px 0 var(--gt-accent);
  }
  .tab:not(.active):hover {
    background: var(--gt-bg-hover);
  }
  .label {
    border: none;
    background: none;
    padding: var(--gt-space-1) var(--gt-space-1) var(--gt-space-1) var(--gt-space-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: default;
  }
  .linked {
    color: var(--gt-text-muted);
    margin-right: 2px;
  }
  .close,
  .open {
    border: none;
    background: none;
    color: var(--gt-text-muted);
    border-radius: var(--gt-radius);
    width: 22px;
    height: 22px;
    align-self: center;
    line-height: 1;
  }
  .close {
    margin-right: var(--gt-space-1);
  }
  .close:hover,
  .open:hover {
    background: var(--gt-bg-hover);
    color: var(--gt-text);
  }
  .open {
    font-size: 16px;
  }
</style>

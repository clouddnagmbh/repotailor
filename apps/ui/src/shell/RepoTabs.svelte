<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<script lang="ts">
  import NavButtons from "../navigation/NavButtons.svelte";
  import { GroupsController } from "../groups/controller.svelte";
  import GroupMenu, { type Menu } from "../groups/GroupMenu.svelte";
  import { barItems } from "../groups/model";
  import type { AppState } from "../state/app.svelte";
  import { summaryText, summarySentence, type WorkspaceState } from "./workspace.svelte";

  let { app, ws, onclone }: { app: AppState; ws: WorkspaceState; onclone: () => void } = $props();

  /** The tab being dragged, for reordering. */
  let dragging = $state<string | null>(null);

  const ctrl = $derived(new GroupsController(app));
  const items = $derived(barItems(app.set));
  let menu = $state<Menu | null>(null);

  async function drop(event: DragEvent, to: number, group: string | null) {
    event.preventDefault();
    const id = dragging;
    dragging = null;
    if (id === null) return;
    // Dropping on a tab of another group (or of none) moves the dragged tab there first.
    const from = (app.set.groups ?? []).find((g) => g.repos.includes(id))?.id ?? null;
    if (from !== group) await ctrl.assign(id, group ?? undefined);
    await app.reorder(id, to);
  }

  /** Dropping on a group header puts the tab into the group. */
  function dropOnGroup(event: DragEvent, group: string) {
    event.preventDefault();
    const id = dragging;
    dragging = null;
    if (id !== null) void ctrl.assign(id, group);
  }
</script>

<div class="bar">
  <div class="tabs" role="tablist" aria-label="Repositories">
    {#each items as item (item.kind === "group" ? `g:${item.group.id}` : item.tab.id)}
      {#if item.kind === "group"}
        <div
          class="group"
          class:has-active={item.hasActive}
          role="presentation"
          data-testid="group-header"
          ondragover={(e) => e.preventDefault()}
          ondrop={(e) => dropOnGroup(e, item.group.id)}
          oncontextmenu={(e) => {
            e.preventDefault();
            menu = { kind: "group", id: item.group.id, x: e.clientX, y: e.clientY };
          }}
        >
          <button
            class="fold"
            aria-expanded={!item.group.collapsed}
            aria-label={`Group ${item.group.name}`}
            title={`${item.open} of ${item.total} open`}
            onclick={() => ctrl.collapse(item.group.id, !item.group.collapsed)}
          >
            <span aria-hidden="true">{item.group.collapsed ? "▸" : "▾"}</span>
            {item.group.name}
            <span class="count">{item.open}/{item.total}</span>
          </button>
          <button
            class="more"
            aria-label={`Actions for group ${item.group.name}`}
            onclick={(e) => (menu = { kind: "group", id: item.group.id, x: e.clientX, y: e.clientY })}>⋯</button
          >
        </div>
      {:else}
      {@const tab = item.tab}
      {@const i = item.index}
      <div
        class="tab"
        class:grouped={item.group !== null}
        oncontextmenu={(e) => {
          e.preventDefault();
          menu = { kind: "tab", id: tab.id, x: e.clientX, y: e.clientY };
        }}
        class:active={tab.id === app.set.active}
        role="presentation"
        draggable="true"
        ondragstart={(e) => {
          dragging = tab.id;
          e.dataTransfer?.setData("text/plain", tab.id);
        }}
        ondragover={(e) => e.preventDefault()}
        ondrop={(e) => drop(e, i, item.group?.id ?? null)}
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
      {/if}
    {/each}
  </div>
  <button class="open" aria-label="Open repository" title="Open repository (⌘O / Ctrl+O)" onclick={app.pick}>+</button>
  <span class="spacer"></span>
  <NavButtons {app} />
  <button class="open" aria-label="Clone repository" title="Clone repository" onclick={onclone}>⇣</button>
  <button class="open" aria-label="Settings" title="Settings (⌘, / Ctrl+,)" onclick={ws.openSettings}>⚙</button>
</div>
{#if menu}
  <GroupMenu {app} {ctrl} {menu} onclose={() => (menu = null)} />
{/if}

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
  .group {
    display: flex;
    align-items: center;
    align-self: center;
    margin-left: var(--rt-space-3);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md);
    color: var(--rt-fg-muted);
  }
  .group.has-active {
    border-color: var(--rt-accent-solid);
  }
  .group button {
    border: none;
    background: none;
    color: inherit;
    padding: 2px var(--rt-space-2);
    white-space: nowrap;
  }
  .group button:hover {
    color: var(--rt-fg);
  }
  .count {
    font-family: var(--rt-font-mono);
    font-size: var(--rt-text-small);
    margin-left: 2px;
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

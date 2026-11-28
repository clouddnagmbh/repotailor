<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The quick switcher (Mod+P): open and recently opened repositories, filtered as you type
     (the kit's fuzzy filter). Up/Down choose, Enter switches or opens, Escape closes. -->
<script lang="ts">
  import { Sparkline } from "@tailor-kit/git-ui";
  import { fuzzyFilter } from "@tailor-kit/shell";
  import { tick } from "svelte";

  import type { RepoTab } from "../commands/types";
  import { gitCommandEntries } from "../gitcmd/open";
  import { scopeEntries } from "../groups/model";
  import type { AppState } from "../state/app.svelte";
  import { activitySentence } from "./tab-activity";
  import { summaryText, type WorkspaceState } from "./workspace.svelte";

  let {
    app,
    ws,
    onclone,
    oninit,
  }: { app: AppState; ws: WorkspaceState; onclone: () => void; oninit: () => void } = $props();

  interface Entry {
    id: string;
    label: string;
    detail: string;
    open: boolean;
    run: () => unknown;
  }

  const entries = $derived.by<Entry[]>(() => {
    const open = app.set.tabs.map<Entry>((t) => ({
      id: `open:${t.id}`,
      label: t.name,
      detail: t.location,
      open: true,
      run: () => app.activate(t.id),
    }));
    const openIds = new Set(app.set.tabs.map((t) => t.id));
    const recent = ws.recent
      .filter((t: RepoTab) => !openIds.has(t.id))
      .map<Entry>((t) => ({ id: `recent:${t.id}`, label: t.name, detail: t.location, open: false, run: () => app.open(t.id) }));
    return [
      ...open,
      ...recent,
      { id: "cmd:clone", label: "Clone repository…", detail: "", open: false, run: onclone },
      { id: "cmd:init", label: "Create repository…", detail: "", open: false, run: oninit },
    ];
  });

  let query = $state("");
  let index = $state(0);
  let listEl = $state<HTMLElement>();
  let returnFocus: HTMLElement | null = null;

  /** Wave 4, strand A: "Paste Git command…" (with nothing typed), and a typed line `git …` opens it with that line. */
  const gitEntries = $derived(gitCommandEntries(app, query).map<Entry>((e) => ({ ...e, open: false })));
  /** Wave 7, strand B: `group:<name> …` (or a chip below) narrows the list to one group. */
  const scoped = $derived(scopeEntries(entries, query, app.set.groups ?? []));
  const shown = $derived(
    gitEntries.length > 0 && query.trim() !== ""
      ? gitEntries
      : [...fuzzyFilter(scoped.entries, scoped.rest, (e) => `${e.label} ${e.detail}`), ...gitEntries],
  );
  const current = $derived(shown[Math.min(index, shown.length - 1)]);

  /** V15: the open repositories that are listed ask for their numbers, once each. */
  $effect(() => {
    if (!ws.switcherOpen) return;
    for (const e of shown) if (e.open) ws.askActivity(e.id.slice(5));
  });

  $effect.pre(() => {
    if (ws.switcherOpen) {
      returnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      query = "";
      index = 0;
    }
  });

  async function close() {
    ws.closeSwitcher();
    await tick();
    if (returnFocus?.isConnected) returnFocus.focus();
    returnFocus = null;
  }

  async function run(entry: Entry | undefined) {
    if (!entry) return;
    await close();
    await entry.run();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "ArrowDown") index = Math.min(index + 1, shown.length - 1);
    else if (e.key === "ArrowUp") index = Math.max(index - 1, 0);
    else if (e.key === "Enter") void run(current);
    else if (e.key === "Escape") void close();
    else if (e.key !== "Tab") return;
    e.preventDefault();
    e.stopPropagation();
    void tick().then(() => listEl?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" }));
  }

  const autofocus = (el: HTMLInputElement) => {
    el.focus();
  };
</script>

{#if ws.switcherOpen}
  <!-- Clicking the backdrop closes; the keyboard equivalent is Escape in the input. -->
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="backdrop" onclick={close}></div>
  <div class="switcher" role="dialog" aria-modal="true" aria-label="Switch repository" data-testid="switcher">
    <input
      role="combobox"
      aria-expanded="true"
      aria-controls="rpt-switcher-list"
      aria-autocomplete="list"
      aria-activedescendant={current ? `rpt-switcher-${shown.indexOf(current)}` : undefined}
      aria-label="Repository"
      placeholder="Switch to a repository"
      data-testid="switcher-input"
      bind:value={query}
      oninput={() => (index = 0)}
      {onkeydown}
      {@attach autofocus}
    />
    {#if (app.set.groups ?? []).length > 0}
      <div class="chips" role="group" aria-label="Groups">
        {#each app.set.groups ?? [] as g (g.id)}
          <button
            class="chip"
            data-testid="switcher-group"
            onmousedown={(e) => e.preventDefault()}
            aria-pressed={scoped.entries !== entries && query.toLowerCase().startsWith(`group:${g.name.toLowerCase()}`)}
            onclick={() => {
              query = `group:${g.name} `;
              index = 0;
            }}>{g.name}</button
          >
        {/each}
      </div>
    {/if}
    <ul id="rpt-switcher-list" role="listbox" aria-label="Repositories" bind:this={listEl}>
      {#each shown as entry, i (entry.id)}
        <!-- Options are chosen with the arrow keys in the input (aria-activedescendant). -->
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          id="rpt-switcher-{i}"
          role="option"
          aria-selected={entry === current}
          class:current={entry === current}
          data-testid="switcher-option"
          onclick={() => run(entry)}
          onpointermove={() => (index = i)}
        >
          <span class="label">{entry.label}</span>
          {#if entry.open}
            <span class="tag">open</span>
            <span class="sum">{summaryText(ws.summaries[entry.id.slice(5)])}</span>
            {@const act = ws.activityOf(entry.id.slice(5))}
            {#if act}
              <span class="act" data-testid="switcher-activity">
                <Sparkline values={act.days} width={64} height={16} label="Commits per day, last 4 weeks" />
                <span class="sr-only">{activitySentence(act)}</span>
              </span>
            {/if}
          {/if}
          <span class="detail">{entry.detail}</span>
        </li>
      {:else}
        <li class="none" role="presentation">No matching repository</li>
      {/each}
    </ul>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: var(--rt-bg-overlay);
    z-index: 20;
  }
  .switcher {
    position: fixed;
    z-index: 21;
    top: 12vh;
    left: 50%;
    transform: translateX(-50%);
    width: min(560px, calc(100vw - 32px));
    background: var(--rt-bg);
    border: 1px solid var(--rt-border);
    border-radius: calc(var(--rt-radius) * 2);
    box-shadow: var(--rt-shadow);
    overflow: hidden;
  }
  input {
    width: 100%;
    padding: 12px 14px;
    border: 0;
    border-bottom: 1px solid var(--rt-border);
    background: transparent;
    color: var(--rt-fg);
    font: inherit;
    outline: none;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: var(--rt-space-2);
    max-height: 50vh;
    overflow-y: auto;
  }
  li {
    display: flex;
    align-items: baseline;
    gap: var(--rt-space-4);
    padding: var(--rt-space-3) var(--rt-space-4);
    border-radius: var(--rt-radius-md);
  }
  li.current {
    background: var(--rt-bg-hover);
  }
  .label {
    font-weight: 600;
  }
  .tag,
  .sum,
  .detail {
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
  }
  .sum {
    font-family: var(--rt-font-mono);
  }
  .detail {
    margin-left: auto;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .act {
    display: inline-flex;
    align-self: center;
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  .none {
    color: var(--rt-fg-muted);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--rt-space-2);
    padding: var(--rt-space-2) var(--rt-space-3);
  }
  .chip {
    border: 1px solid var(--rt-border);
    background: none;
    color: var(--rt-fg-muted);
    border-radius: var(--rt-radius-md);
    padding: 0 var(--rt-space-3);
  }
  .chip[aria-pressed="true"] {
    border-color: var(--rt-accent-solid);
    color: var(--rt-fg);
  }
</style>

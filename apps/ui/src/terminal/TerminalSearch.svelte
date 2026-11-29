<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The search bar of one terminal pane. Enter = next, Shift+Enter = previous, Esc closes. -->
<script lang="ts">
  import { onMount } from "svelte";

  import { countLabel, regexProblem } from "./search-model";

  let {
    query = $bindable(""),
    caseSensitive = $bindable(false),
    regex = $bindable(false),
    index,
    count,
    onfind,
    onclose,
  }: {
    query: string;
    caseSensitive: boolean;
    regex: boolean;
    index: number;
    count: number;
    onfind: (forward: boolean, incremental: boolean) => void;
    onclose: () => void;
  } = $props();

  let input: HTMLInputElement;
  const problem = $derived(regex ? regexProblem(query) : null);
  const label = $derived(problem ? "" : countLabel(query, index, count));

  onMount(() => {
    input.focus();
    input.select();
  });

  function key(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    } else if (e.key === "Enter") {
      e.preventDefault();
      onfind(!e.shiftKey, false);
    }
  }
</script>

<div class="bar" role="search" data-testid="terminal-search">
  <input
    bind:this={input}
    bind:value={query}
    type="text"
    placeholder="Find"
    aria-label="Find in terminal"
    aria-invalid={problem ? "true" : undefined}
    data-testid="terminal-search-input"
    spellcheck="false"
    autocomplete="off"
    oninput={() => queueMicrotask(() => onfind(true, true))}
    onkeydown={key}
  />
  <span class="count" class:bad={!!problem || (query !== "" && count === 0)} aria-live="polite" data-testid="terminal-search-count">
    {problem ?? label}
  </span>
  <button class="tog" class:on={caseSensitive} aria-pressed={caseSensitive} title="Match case" aria-label="Match case" data-testid="terminal-search-case" onclick={() => { caseSensitive = !caseSensitive; queueMicrotask(() => onfind(true, true)); input.focus(); }}>Aa</button>
  <button class="tog" class:on={regex} aria-pressed={regex} title="Regular expression" aria-label="Regular expression" data-testid="terminal-search-regex" onclick={() => { regex = !regex; queueMicrotask(() => onfind(true, true)); input.focus(); }}>.*</button>
  <button class="tog" title="Previous match (Shift+Enter)" aria-label="Previous match" data-testid="terminal-search-prev" onclick={() => onfind(false, false)}>↑</button>
  <button class="tog" title="Next match (Enter)" aria-label="Next match" data-testid="terminal-search-next" onclick={() => onfind(true, false)}>↓</button>
  <button class="tog" title="Close (Esc)" aria-label="Close search" data-testid="terminal-search-close" onclick={onclose}>✕</button>
</div>

<style>
  .bar {
    position: absolute;
    top: var(--rt-space-2);
    right: var(--rt-space-4);
    z-index: 5;
    display: flex;
    align-items: center;
    gap: var(--rt-space-1);
    padding: var(--rt-space-1) var(--rt-space-2);
    background: var(--rt-bg);
    color: var(--rt-fg);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md, 6px);
    box-shadow: 0 2px 8px color-mix(in srgb, var(--rt-fg) 18%, transparent);
  }
  input {
    width: 14em;
    font: inherit;
    padding: 2px var(--rt-space-2);
    color: inherit;
    background: var(--rt-bg);
    border: 1px solid var(--rt-border);
    border-radius: 4px;
  }
  input[aria-invalid="true"] {
    border-color: var(--rt-danger);
  }
  .count {
    min-width: 6em;
    font-size: 0.85em;
    color: var(--rt-fg-muted, var(--rt-fg));
  }
  .count.bad {
    color: var(--rt-danger-fg, var(--rt-danger));
  }
  .tog {
    font: inherit;
    min-width: 2em;
    padding: 2px var(--rt-space-1);
    color: inherit;
    background: transparent;
    border: 1px solid transparent;
    border-radius: 4px;
    cursor: pointer;
  }
  .tog:hover {
    background: var(--rt-bg-hover, var(--rt-accent-subtle));
  }
  .tog.on {
    background: var(--rt-accent-subtle);
    color: var(--rt-accent-subtle-fg);
    border-color: var(--rt-accent);
  }
</style>

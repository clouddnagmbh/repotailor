<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 8, strand A: one section of the sidebar: a header that folds it (with a count) and the
     rows below it. The section is a labelled region so tests and screen readers find it by name. -->
<script lang="ts">
  import { Icon } from "@tailor-kit/ui";
  import type { Snippet } from "svelte";

  let {
    title,
    count,
    open = $bindable(true),
    forceOpen = false,
    testid,
    children,
  }: {
    title: string;
    count?: number;
    open?: boolean;
    /** Open whatever `open` says (a filter is active). */
    forceOpen?: boolean;
    testid?: string;
    children: Snippet;
  } = $props();

  const shown = $derived(open || forceOpen);
</script>

<section class="section" aria-label={title} data-testid={testid}>
  <button class="head" aria-expanded={shown} onclick={() => (open = !open)}>
    <span class="chev" class:open={shown}><Icon name="chevron-right" size="sm" /></span>
    <span class="title">{title}</span>
    {#if count !== undefined}<span class="count">{count}</span>{/if}
  </button>
  {#if shown}<div class="body">{@render children()}</div>{/if}
</section>

<style>
  .section {
    padding-bottom: var(--rt-space-3);
  }
  .head {
    display: flex;
    align-items: center;
    gap: var(--rt-space-2);
    width: 100%;
    height: var(--rt-row-h);
    padding: 0 var(--rt-space-5) 0 var(--rt-space-3);
    border: none;
    background: none;
    color: var(--rt-fg-muted);
    font: var(--rt-font-caption);
    text-transform: uppercase;
    letter-spacing: var(--rt-tracking-caps);
    cursor: pointer;
    text-align: left;
  }
  .head:hover {
    color: var(--rt-fg);
  }
  .chev {
    display: inline-flex;
    transition: transform var(--rt-motion-fast) var(--rt-ease);
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .title {
    flex: 1;
  }
  .count {
    font-variant-numeric: tabular-nums;
    color: var(--rt-fg-subtle);
    font-weight: var(--rt-weight-regular);
  }
</style>

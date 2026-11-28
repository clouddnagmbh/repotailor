<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 8, strand A: an empty place says one sentence and offers the one next action (no blank
     panel, no paragraph). `compact` is the one-line form for lists in the sidebar. -->
<script lang="ts">
  import { Button, Icon } from "@tailor-kit/ui";

  let {
    title,
    text,
    icon,
    action,
    compact = false,
    testid = "empty",
  }: {
    title: string;
    text?: string;
    icon?: string;
    /** The one next step. */
    action?: { label: string; run: () => unknown };
    compact?: boolean;
    testid?: string;
  } = $props();
</script>

<div class="empty" class:compact data-testid={testid}>
  {#if icon && !compact}<span class="icon"><Icon name={icon} size="lg" /></span>{/if}
  <p class="title">{title}</p>
  {#if text && !compact}<p class="text">{text}</p>{/if}
  {#if action}
    {#if compact}
      <button class="link" onclick={action.run}>{action.label}</button>
    {:else}
      <Button size="sm" variant="secondary" onclick={action.run}>{action.label}</Button>
    {/if}
  {/if}
</div>

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--rt-space-3);
    padding: var(--rt-space-8) var(--rt-space-6);
    text-align: center;
    color: var(--rt-fg-muted);
  }
  .empty.compact {
    flex-direction: row;
    justify-content: flex-start;
    gap: var(--rt-space-3);
    padding: var(--rt-space-2) var(--rt-space-5);
    min-height: var(--rt-row-h);
    font: var(--rt-font-small);
  }
  .icon {
    display: inline-flex;
    color: var(--rt-fg-subtle);
  }
  p {
    margin: 0;
  }
  .title {
    color: var(--rt-fg);
    font: var(--rt-font-title);
  }
  .compact .title {
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
  }
  .text {
    max-width: 38ch;
    font: var(--rt-font-body);
  }
  .link {
    border: none;
    background: none;
    padding: 0;
    color: var(--rt-accent);
    font: inherit;
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
</style>

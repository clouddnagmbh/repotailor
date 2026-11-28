<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The small branch map of the sidebar (wave 8, strand E; V1): the same map without labels, with
     its count in words; a click opens the full map. -->
<script lang="ts">
  import { BranchMap, getGitViews } from "@tailor-kit/git-ui";

  import type { RegionProps } from "../shell/regions";
  import { BranchMapStore } from "./branchmap.svelte";

  let { app }: RegionProps = $props();
  // svelte-ignore state_referenced_locally
  const store = new BranchMapStore(app);
  const views = getGitViews();
  const count = $derived(store.input?.refs.length ?? 0);
  $effect(() => {
    void store.app.reloadCount;
    store.ensure();
  });
</script>

{#if store.input}
  <button class="compact" data-testid="branch-map-compact" title="Open the branch map" onclick={() => views.open({ kind: "extension", id: "viz/map", props: {} })}>
    <BranchMap input={store.input} compact />
    <span class="count">{count} {count === 1 ? "branch" : "branches"} · open map</span>
  </button>
{/if}

<style>
  .compact {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    width: calc(100% - 16px);
    margin: 2px 8px 8px;
    padding: 6px 8px 6px;
    border: 1px solid transparent;
    border-radius: var(--rt-radius-md);
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .compact:hover {
    background: var(--rt-bg-hover);
  }
  .compact:focus-visible {
    outline: var(--rt-focus-width) solid var(--rt-accent);
    outline-offset: 1px;
  }
  .count {
    color: var(--rt-fg-subtle);
    font: var(--rt-font-caption);
  }
</style>

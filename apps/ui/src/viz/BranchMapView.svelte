<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The branch map (wave 8, strand E; V1): every local branch as a line from where it forked to
     its tip, merges as links, the default branch in the middle. Click selects a branch, double
     click (or Shift+Enter) switches to it through the usual "Switch branch" plan. -->
<script lang="ts">
  import { BranchMap, getGitHost, openGitWizard, type ExtensionGitViewProps } from "@tailor-kit/git-ui";
  import { Banner, EmptyState, Spinner } from "@tailor-kit/ui";

  import type { BranchMapStore } from "./branchmap.svelte";

  let { props }: ExtensionGitViewProps = $props();
  const host = getGitHost();
  const store = $derived(props.store as BranchMapStore | undefined);
  let selected = $state<string | null>(null);

  $effect(() => {
    void store?.app.reloadCount;
    store?.ensure();
  });
</script>

{#if !store}
  <EmptyState icon="graph" title="Branch map" text="Open this view from the Git panel." />
{:else}
  <div class="page" data-testid="branch-map-view">
    <header>
      <h2>Branch map</h2>
      <p class="muted">Where each branch forked and where it is now. Click to select, double-click to switch.</p>
    </header>
    {#if store.error}<Banner tone="warn" title="That did not work">{store.error}</Banner>{/if}
    {#if !store.input}
      <div class="loading"><Spinner /> <span>Drawing the map…</span></div>
    {:else}
      <BranchMap input={store.input} {selected} onselect={(n) => (selected = n)} onopen={(n) => void openGitWizard(host, { kind: "switch", preset: { target: n } })} />
    {/if}
  </div>
{/if}

<style>
  .page { padding: var(--rt-space-5); display: flex; flex-direction: column; gap: var(--rt-space-4); overflow: auto; min-height: 0; }
  h2 { font-size: 15px; margin: 0; }
  .muted { color: var(--rt-fg-muted); margin: 0; }
  .loading { display: flex; gap: var(--rt-space-2); align-items: center; }
</style>

<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The view "Signatures" (wave 1, strand D): the newest commits of the repository in graph order,
     each with its signature badge (valid, not trusted, invalid, unknown key, not signed). A row
     opens the details. The kit's graph rows have no badge slot yet; this view is the graph's
     signature column until they do. -->
<script lang="ts">
  import { getGitHost, type ExtensionGitViewProps } from "@tailor-kit/git-ui";
  import { Badge, EmptyState, Spinner } from "@tailor-kit/ui";

  import SignatureDetails from "./SignatureDetails.svelte";
  import { RECENT, type SignatureStore, signatureBadge } from "./signing-state.svelte";

  let { repository, props }: ExtensionGitViewProps = $props();

  const host = getGitHost();
  const store = $derived(props.store as SignatureStore | undefined);
  const commits = $derived(store?.recent(repository) ?? null);
  const rows = $derived(
    (commits ?? []).map((c) => ({ commit: c, badge: signatureBadge(store?.get(repository, c.oid)) })),
  );

  function open(oid: string) {
    void host.showDialog({ title: "Signature", component: SignatureDetails, props: { store, repository, oid }, width: 480 });
  }
</script>

{#if !store}
  <EmptyState icon="lock" title="Signatures" text="Open this view from the graph or the repository's actions." />
{:else if commits === null}
  <div class="loading"><Spinner /></div>
{:else if commits.length === 0}
  <EmptyState icon="lock" title="No commits yet" text="Signatures show here once the repository has commits." />
{:else}
  <p class="intro">The newest {Math.min(commits.length, RECENT)} commits and their signatures.</p>
  <ul class="rows" data-testid="signature-rows">
    {#each rows as row (row.commit.oid)}
      <li>
        <button
          type="button"
          class="row"
          data-testid="signature-row"
          data-oid={row.commit.oid}
          data-state={row.badge.state}
          title={row.badge.explanation}
          onclick={() => open(row.commit.oid)}
        >
          <span class="oid">{row.commit.oid.slice(0, 7)}</span>
          <span class="summary">{row.commit.summary}</span>
          <span class="author">{row.commit.author}</span>
          <Badge value={row.badge.label} tone={row.badge.tone} data-testid="signature-badge" />
        </button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .loading {
    display: flex;
    justify-content: center;
    padding: var(--rt-space-6);
  }
  .intro {
    margin: var(--rt-space-4) var(--rt-space-5) var(--rt-space-2);
    color: var(--rt-fg-muted);
  }
  .rows {
    list-style: none;
    margin: 0;
    padding: 0 var(--rt-space-3) var(--rt-space-4);
  }
  .row {
    display: grid;
    grid-template-columns: 5rem minmax(0, 1fr) minmax(0, 12rem) max-content;
    align-items: center;
    gap: var(--rt-space-4);
    width: 100%;
    padding: var(--rt-space-2) var(--rt-space-3);
    border: 0;
    border-radius: var(--rt-radius-sm);
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .row:hover {
    background: var(--rt-bg-hover);
  }
  .row:focus-visible {
    outline: var(--rt-focus-ring);
  }
  .oid {
    font-family: var(--rt-font-mono);
    color: var(--rt-fg-muted);
  }
  .summary,
  .author {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .author {
    color: var(--rt-fg-muted);
  }
</style>

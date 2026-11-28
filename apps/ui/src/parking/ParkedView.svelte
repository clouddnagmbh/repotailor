<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The view "Parked changes" (wave 2, strand E): what switching away from a branch with open
     changes parked, per branch. Bring back puts the changes into the working copy now (on a branch
     that moved, three-way; on a conflict they stay parked and the files are named); Drop removes
     them after a snapshot kept them. Also for branches that were deleted since. -->
<script lang="ts">
  import { type ExtensionGitViewProps } from "@tailor-kit/git-ui";
  import { Badge, Button, EmptyState, Spinner } from "@tailor-kit/ui";

  import { BackendError } from "../commands/backend";
  import type { ParkingStore } from "./state.svelte";

  let { repository, props }: ExtensionGitViewProps = $props();

  const store = $derived(props.store as ParkingStore | undefined);
  const list = $derived(store?.list(repository) ?? null);

  let message = $state<string | null>(null);
  let error = $state<string | null>(null);
  /** The branch whose drop is waiting for a second click. */
  let confirming = $state<string | null>(null);
  let busy = $state(false);

  async function act(f: () => Promise<string | void>) {
    busy = true;
    error = null;
    message = null;
    try {
      message = (await f()) ?? null;
    } catch (e) {
      error = BackendError.from(e).message;
    } finally {
      busy = false;
      confirming = null;
    }
  }

  const when = (t: number) => new Date(t * 1000).toLocaleString();
</script>

{#if !store}
  <EmptyState icon="stash" title="Parked changes" text="Open this view from the repository's actions." />
{:else if list === null}
  <div class="loading"><Spinner /></div>
{:else}
  <p class="intro">
    Switching branches with open changes parks them per branch and brings them back when you return.
  </p>
  {#if message}<p class="note" role="status" data-testid="parked-message">{message}</p>{/if}
  {#if error}<p class="error" role="alert" data-testid="parked-error">{error}</p>{/if}
  {#if list.length === 0}
    <EmptyState icon="stash" title="Nothing is parked" text="Changes you leave behind when switching branches show up here." />
  {:else}
    <ul class="rows" data-testid="parked-rows">
      {#each list as p (p.reference)}
        <li class="row" data-testid="parked-row" data-branch={p.branch} data-orphaned={p.orphaned}>
          <div class="head">
            <strong class="branch" data-testid="parked-branch">{p.branch}</strong>
            {#if p.orphaned}<Badge value="Branch deleted" tone="warn" data-testid="parked-orphaned" />{/if}
            <span class="when">{when(p.time)}</span>
            <span class="count" data-testid="parked-count">{p.files.length} {p.files.length === 1 ? "file" : "files"}</span>
            <span class="actions">
              <Button variant="secondary" disabled={busy} data-testid="parked-unpark" onclick={() => act(() => store!.unpark(p.branch))}>
                Bring back
              </Button>
              {#if confirming === p.branch}
                <Button variant="danger" disabled={busy} data-testid="parked-drop-confirm" onclick={() => act(() => store!.drop(p.branch))}>
                  Drop for good
                </Button>
                <Button variant="ghost" onclick={() => (confirming = null)}>Keep</Button>
              {:else}
                <Button variant="ghost" disabled={busy} data-testid="parked-drop" onclick={() => (confirming = p.branch)}>Drop…</Button>
              {/if}
            </span>
          </div>
          <ul class="files">
            {#each p.files as f (f)}<li>{f}</li>{/each}
          </ul>
          {#if confirming === p.branch}
            <p class="note">A snapshot keeps these changes; you can bring them back from the timeline.</p>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
{/if}

<style>
  .loading {
    display: flex;
    justify-content: center;
    padding: var(--rt-space-6);
  }
  .intro,
  .note,
  .error {
    margin: var(--rt-space-4) var(--rt-space-5) var(--rt-space-2);
  }
  .intro,
  .note {
    color: var(--rt-fg-muted);
  }
  .error {
    color: var(--rt-danger, #c0392b);
  }
  .rows {
    list-style: none;
    margin: 0;
    padding: 0 var(--rt-space-4) var(--rt-space-4);
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
  }
  .row {
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md);
    padding: var(--rt-space-3) var(--rt-space-4);
  }
  .head {
    display: flex;
    align-items: center;
    gap: var(--rt-space-3);
    flex-wrap: wrap;
  }
  .branch {
    font-family: var(--rt-font-mono);
  }
  .when,
  .count {
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
  }
  .actions {
    margin-left: auto;
    display: flex;
    gap: var(--rt-space-2);
  }
  .files {
    list-style: none;
    margin: var(--rt-space-2) 0 0;
    padding: 0;
    font-family: var(--rt-font-mono);
    font-size: var(--rt-text-small);
    color: var(--rt-fg-muted);
  }
</style>

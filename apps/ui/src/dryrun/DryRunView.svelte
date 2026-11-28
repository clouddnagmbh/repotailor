<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 2, strand C: the preview of a dry run (`dryrun/preview`, props `{ action }`). It runs the
     action in memory (`DryRunApi.run`; nothing in the repository changes) and shows what would
     happen: the ref moves with the real ids, the graph as it would be (the kit's graph view on
     `DryRun.graph`), the files with their diff, conflicts and warnings. "Accept" writes exactly
     that (one operation, undoable); "Discard" forgets it, as does closing the view. When the
     repository moved since, accepting is refused and "Try again" makes a new dry run. -->
<script lang="ts">
  import { getGitHost, type ExtensionGitViewProps } from "@tailor-kit/git-ui";
  import type { GitAction, GitDiff } from "@tailor-kit/git-ui/types";
  import FileDiff from "@tailor-kit/git-ui/graph/FileDiff.svelte";
  import { Banner, Button, EmptyState, Skeleton } from "@tailor-kit/ui";
  import { onDestroy } from "svelte";

  import type { Backend } from "../commands/backend";
  import type { DryRun } from "../commands/types";
  import PreviewGraph from "./PreviewGraph.svelte";
  import { CHANGE_LABEL, refLine } from "./text";

  let { props, close }: ExtensionGitViewProps = $props();

  const host = getGitHost();
  const backend = host.backend as Backend;
  const action = $derived(props.action as GitAction | undefined);

  let dry = $state<DryRun | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let chosen = $state<string | null>(null);
  let diff = $state<GitDiff | null>(null);
  let diffError = $state<string | null>(null);
  /** Kept in the backend until accepted, discarded or this view closes. */
  let kept: string | null = null;
  let token = 0;

  const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

  async function forget(): Promise<void> {
    const id = kept;
    kept = null;
    if (id) await backend.dryRun.discard(id).catch(() => {});
  }

  async function run(a: GitAction): Promise<void> {
    const mine = ++token;
    await forget();
    dry = null;
    error = null;
    chosen = null;
    try {
      const d = await backend.dryRun.run(a);
      if (mine !== token) {
        if (d.id) void backend.dryRun.discard(d.id);
        return;
      }
      kept = d.id || null;
      dry = d;
      chosen = d.files[0]?.path ?? null;
    } catch (e) {
      if (mine === token) error = message(e);
    }
  }

  $effect(() => {
    if (action) void run(action);
  });

  $effect(() => {
    const d = dry;
    const path = chosen;
    diff = null;
    diffError = null;
    if (!d?.id || !path) return;
    backend.dryRun
      .fileDiff(d.id, path)
      .then((x) => {
        if (dry === d && chosen === path) diff = x;
      })
      .catch((e: unknown) => {
        if (dry === d && chosen === path) diffError = message(e);
      });
  });

  async function accept(): Promise<void> {
    if (!dry?.id) return;
    busy = true;
    error = null;
    const id = dry.id;
    kept = null;
    try {
      await backend.dryRun.accept(id);
      await host.reload();
      close();
    } catch (e) {
      // Accepting drops the dry run either way; a new one shows the repository as it is now.
      error = message(e);
      dry = null;
    } finally {
      busy = false;
    }
  }

  async function discard(): Promise<void> {
    await forget();
    close();
  }

  onDestroy(() => void forget());

  const head = $derived(dry?.refs.find((r) => r.name === "HEAD")?.after ?? dry?.graph.head ?? undefined);
</script>

<div class="dryrun" data-testid="dryrun-view">
  {#if !action}
    <EmptyState icon="graph" title="Dry run" text="Choose “Try first…” on a branch, a commit or the commit form." />
  {:else}
    <header class="head">
      <div class="what">
        <h2 data-testid="dryrun-summary">{dry?.summary ?? "Trying it in memory…"}</h2>
        <p class="note">A dry run: nothing in the repository has changed yet.</p>
      </div>
      <div class="buttons">
        {#if error}
          <Button data-testid="dryrun-retry" icon="redo" onclick={() => action && run(action)}>Try again</Button>
        {/if}
        <Button data-testid="dryrun-discard" variant="ghost" onclick={discard}>Discard</Button>
        <Button
          data-testid="dryrun-accept"
          variant="primary"
          loading={busy}
          disabled={!dry?.id || !!dry?.blocked}
          onclick={accept}>Accept</Button
        >
      </div>
    </header>

    {#if error}
      <Banner tone="danger" data-testid="dryrun-error">{error}</Banner>
    {/if}

    {#if !dry && !error}
      <div class="loading"><Skeleton lines={6} label="Running the dry run" /></div>
    {:else if dry}
      {#if dry.blocked}
        <Banner tone="warn" data-testid="dryrun-blocked" title="This cannot be done now">{dry.blocked.message}</Banner>
      {/if}
      {#if dry.conflicts?.length}
        <Banner tone="warn" data-testid="dryrun-conflicts" title="These files would conflict">
          {dry.conflicts.join(", ")}. Accepting starts the merge; you then decide each conflict.
        </Banner>
      {/if}
      {#each dry.warnings ?? [] as w (w)}
        <Banner tone="info">{w}</Banner>
      {/each}

      <ul class="refs" data-testid="dryrun-refs">
        {#each dry.refs as r (r.name)}
          <li>{refLine(r)}</li>
        {/each}
        {#if dry.left_behind?.length}
          <li class="behind">
            {dry.left_behind.length === 1 ? "1 commit is" : `${dry.left_behind.length} commits are`} no longer on a branch afterwards; the backup keeps them.
          </li>
        {/if}
      </ul>

      <div class="panes">
        <section class="graph" aria-label="The graph afterwards">
          {#key dry.id || dry.summary}
            <PreviewGraph {dry} select={head} />
          {/key}
        </section>
        <section class="files" aria-label="Changed files">
          {#if dry.files.length === 0}
            <EmptyState icon="check" size="sm" title="No files change" text="Only branches move." />
          {:else}
            <ul class="list" data-testid="dryrun-files">
              {#each dry.files as f (f.path)}
                <li>
                  <button
                    type="button"
                    class:chosen={chosen === f.path}
                    aria-pressed={chosen === f.path}
                    data-testid="dryrun-file"
                    onclick={() => (chosen = f.path)}
                  >
                    <span class="change">{CHANGE_LABEL[f.change] ?? f.change}</span>
                    <span class="path">{f.path}</span>
                  </button>
                </li>
              {/each}
            </ul>
            <div class="diff" data-testid="dryrun-diff">
              <FileDiff {diff} error={diffError} />
            </div>
          {/if}
        </section>
      </div>
    {/if}
  {/if}
</div>

<style>
  .dryrun {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3, 12px);
    height: 100%;
    min-height: 0;
    padding: var(--rt-space-3, 12px);
    box-sizing: border-box;
  }
  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--rt-space-3, 12px);
  }
  h2 {
    margin: 0;
    font-size: var(--rt-font-size-lg, 15px);
  }
  .note {
    margin: 4px 0 0;
    color: var(--rt-text-muted);
  }
  .buttons {
    display: flex;
    gap: var(--rt-space-2, 8px);
    flex-shrink: 0;
  }
  .refs {
    margin: 0;
    padding: 0;
    list-style: none;
    font-family: var(--rt-font-mono, monospace);
    font-size: var(--rt-font-size-sm, 12px);
  }
  .behind {
    font-family: inherit;
    color: var(--rt-text-muted);
  }
  .panes {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: var(--rt-space-3, 12px);
    flex: 1;
    min-height: 0;
  }
  .graph,
  .files {
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: auto;
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md, 6px);
  }
  .list {
    margin: 0;
    padding: 4px;
    list-style: none;
    border-bottom: 1px solid var(--rt-border);
  }
  .list button {
    display: flex;
    gap: 8px;
    width: 100%;
    padding: 4px 6px;
    border: 0;
    border-radius: var(--rt-radius-sm, 4px);
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .list button.chosen {
    background: var(--rt-surface-selected, var(--rt-surface-hover));
  }
  .change {
    width: 5em;
    color: var(--rt-text-muted);
  }
  .path {
    font-family: var(--rt-font-mono, monospace);
  }
  .diff {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
  .loading {
    padding: var(--rt-space-3, 12px);
  }
</style>

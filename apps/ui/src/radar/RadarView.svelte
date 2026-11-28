<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The view "Conflict radar" (wave 2, strand D): for each target of the current branch (its
     upstream, the default branch, open pull requests whose head is here) what a merge would do:
     the files that collide with their lines, the files that merge cleanly, local changes in the
     way. "Try the merge…" opens the merge as a dry run (strand C's view `dryrun/preview`, with the
     action in `props.action`). Everything here is computed in memory; nothing is merged. -->
<script lang="ts">
  import { RadarMatrix, type ExtensionGitViewProps } from "@tailor-kit/git-ui";
  import { Badge, Banner, Button, EmptyState, Spinner } from "@tailor-kit/ui";

  import type { ConflictForecast } from "../commands/types";
  import { radarMatrix } from "./matrix";
  import { type RadarStore, summary, targetLabel, targetName } from "./radar-state.svelte";

  let { repository, props }: ExtensionGitViewProps = $props();

  const store = $derived(props.store as RadarStore | undefined);
  const tryMerge = $derived(props.tryMerge as ((f: ConflictForecast) => void) | undefined);
  const radar = $derived(store?.get(repository) ?? null);
  const error = $derived(store?.errors[repository]);
  const matrix = $derived(radar ? radarMatrix(radar.forecasts) : null);
  let picked = $state<{ path: string; column: string } | null>(null);
  const pickedNote = $derived.by(() => {
    if (!picked || !matrix) return null;
    const row = matrix.rows.find((r) => r.path === picked!.path);
    const col = matrix.columns.find((c) => c.id === picked!.column);
    const state = row?.cells[picked.column];
    if (!row || !col || !state) return null;
    const what = state === "conflict" ? `collides in ${row.notes?.[picked.column] ?? "some lines"}` : state === "local" ? "has local changes in the way" : "merges cleanly";
    return `${row.path.replace(/^\//, "")} with ${col.label}: ${what}.`;
  });
  const when = $derived(radar && radar.computed > 0 ? new Date(radar.computed * 1000).toLocaleTimeString() : null);

  function tone(f: ConflictForecast): "danger" | "warn" | "ok" | "neutral" {
    if (f.conflicts > 0) return "danger";
    if ((f.uncommitted?.length ?? 0) > 0) return "warn";
    return f.up_to_date ? "neutral" : "ok";
  }
</script>

{#if !store}
  <EmptyState icon="merge" title="Conflict radar" text="Open this view from the Git panel." />
{:else if error && !radar}
  <div class="pad">
    <Banner tone="warn" title="The radar could not look ahead">{error}</Banner>
  </div>
{:else if !radar}
  <div class="loading"><Spinner /> <span>Looking ahead…</span></div>
{:else if !radar.branch}
  <EmptyState icon="merge" title="No branch checked out" text="The radar compares the current branch with others. Switch to a branch first." />
{:else}
  <header class="head">
    <p>
      What merging into <strong>{radar.branch}</strong> would do, worked out without changing anything.
      {#if when}<span class="muted">As of {when}{radar.pending ? ", a newer look is due" : ""}.</span>{/if}
    </p>
    <Button size="sm" variant="ghost" icon="sync" loading={store.refreshing} onclick={() => store.refresh(repository)} data-testid="radar-refresh">Look again</Button>
  </header>
  {#each radar.problems ?? [] as p (p)}
    <div class="pad"><Banner tone="warn">{p}</Banner></div>
  {/each}
  {#if radar.forecasts.length === 0}
    <EmptyState
      icon="merge"
      title="Nothing to compare with"
      text="This branch has no upstream, there is no default branch here and no pull request head has been fetched."
    />
  {:else}
    {#if matrix && matrix.rows.length > 0}
      <section class="matrix" aria-label="Files by the other side of the merge" data-testid="radar-picture">
        <RadarMatrix columns={matrix.columns} rows={matrix.rows} onselect={(path, column) => (picked = { path, column })} />
        <p class="picked muted" data-testid="radar-picked" aria-live="polite">{pickedNote ?? "Click a cell to see the lines."}</p>
      </section>
    {/if}
    <ul class="forecasts" data-testid="radar-forecasts">
      {#each radar.forecasts as f (f.reference)}
        <li class="forecast" data-testid="radar-forecast" data-target={f.target.kind} data-conflicts={f.conflicts}>
          <div class="title">
            <Badge value={targetLabel(f.target)} tone={tone(f)} />
            <span class="ref">{targetName(f)}</span>
            <span class="summary" data-testid="radar-summary">{summary(f)}</span>
            {#if !f.up_to_date && !f.fast_forward && tryMerge}
              <Button size="sm" variant={f.conflicts > 0 ? "primary" : "secondary"} icon="merge" onclick={() => tryMerge(f)} data-testid="radar-try-merge">Try the merge…</Button>
            {/if}
          </div>
          {#if (f.uncommitted?.length ?? 0) > 0}
            <p class="warn" data-testid="radar-uncommitted">
              Local changes in {f.uncommitted!.length === 1 ? "a file" : `${f.uncommitted!.length} files`} that {targetName(f)} changes too; a merge would stop until they are committed or parked:
              {f.uncommitted!.join(", ")}
            </p>
          {/if}
          {#if f.files.length > 0}
            <ul class="files" data-testid="radar-files">
              {#each f.files as file (file.path)}
                <li class:conflict={file.conflicts.length > 0} data-testid="radar-file" data-path={file.path}>
                  <span class="path">{file.path.slice(1)}</span>
                  {#if file.conflicts.length > 0}
                    <span class="what">collides: {file.conflicts.join(", ")}</span>
                  {:else}
                    <span class="what muted">merges cleanly ({file.clean} {file.clean === 1 ? "change" : "changes"})</span>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
{/if}

<style>
  .loading {
    display: flex;
    gap: var(--rt-space-2);
    align-items: center;
    justify-content: center;
    padding: var(--rt-space-6);
    color: var(--rt-fg-muted);
  }
  .pad {
    padding: var(--rt-space-2) var(--rt-space-5);
  }
  .head {
    display: flex;
    gap: var(--rt-space-3);
    align-items: center;
    justify-content: space-between;
    padding: var(--rt-space-4) var(--rt-space-5) var(--rt-space-2);
  }
  .head p {
    margin: 0;
  }
  .muted {
    color: var(--rt-fg-muted);
  }
  .matrix {
    margin: 0 var(--rt-space-5) var(--rt-space-4);
    padding: var(--rt-space-4);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-lg);
    background: var(--rt-surface-2);
  }
  .picked {
    margin: var(--rt-space-3) 0 0;
    min-height: 18px;
  }
  .forecasts {
    list-style: none;
    margin: 0;
    padding: 0 var(--rt-space-5) var(--rt-space-5);
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-4);
  }
  .title {
    display: flex;
    flex-wrap: wrap;
    gap: var(--rt-space-3);
    align-items: center;
  }
  .ref {
    font-family: var(--rt-font-mono, monospace);
  }
  .summary {
    flex: 1;
  }
  .warn {
    margin: var(--rt-space-2) 0 0;
    color: var(--rt-warn, var(--rt-fg));
  }
  .files {
    list-style: none;
    margin: var(--rt-space-2) 0 0;
    padding: 0;
  }
  .files li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) max-content;
    gap: var(--rt-space-4);
    padding: var(--rt-space-1) var(--rt-space-2);
    border-radius: var(--rt-radius-sm, 4px);
  }
  .files li.conflict {
    background: var(--rt-danger-subtle, transparent);
  }
  .path {
    font-family: var(--rt-font-mono, monospace);
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>

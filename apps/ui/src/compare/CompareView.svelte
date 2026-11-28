<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 8, strand D (docs/wellen/welle-8.md, 7.3): "Compare", the view `sync-actions/compare`
     (props `{ left?, right? }`). Two pickers (swap with ⇄; the first choice is the branch against
     its upstream), the commits only on the left and only on the right in two columns (the
     numbers of `git log a..b` and `b..a`), the files that differ with +/− bars and the line diff
     of the chosen one inline. Reads only; the view never changes the repository. -->
<script lang="ts">
  import { getGitHost, type ExtensionGitViewProps } from "@tailor-kit/git-ui";
  import FileDiff from "@tailor-kit/git-ui/graph/FileDiff.svelte";
  import type { GitChangedFile, GitDiff, GitRef } from "@tailor-kit/git-ui/types";
  import { Banner, EmptyState, IconButton, Select, Skeleton } from "@tailor-kit/ui";

  import type { Backend } from "../commands/backend";
  import type { SyncOverview } from "../commands/types";
  import DivergeDiagram from "../sync/DivergeDiagram.svelte";
  import { ago, hiddenCount, plural } from "../sync/model";
  import { barWidths, countLines, defaults, refChoices, type LineCounts } from "./model";

  let { props }: ExtensionGitViewProps = $props();

  const host = getGitHost();
  const backend = host.backend as Backend;

  let refs = $state<GitRef[]>([]);
  // The view is opened with its two sides; later changes of `props` do not move the pickers.
  // svelte-ignore state_referenced_locally
  let left = $state(typeof props.left === "string" ? props.left : "");
  // svelte-ignore state_referenced_locally
  let right = $state(typeof props.right === "string" ? props.right : "");
  let overview = $state<SyncOverview | null>(null);
  let files = $state<GitChangedFile[] | null>(null);
  let counts = $state<Record<string, LineCounts>>({});
  let chosen = $state<string | null>(null);
  let diff = $state<GitDiff | null>(null);
  let diffError = $state<string | null>(null);
  let error = $state<string | null>(null);
  let ready = $state(false);
  const now = Math.floor(Date.now() / 1000);
  let token = 0;

  const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
  const choices = $derived(refChoices(refs));
  const same = $derived(left !== "" && left === right);
  const largest = $derived(Math.max(0, ...Object.values(counts).map((c) => c.added + c.removed)));

  // The first look: the refs, then the pickers' defaults.
  $effect(() => {
    let live = true;
    void (async () => {
      try {
        const [all, status] = await Promise.all([backend.git.refs(), backend.git.status()]);
        if (!live) return;
        refs = all;
        const d = defaults(all, status.branch, status.upstream);
        if (!left) left = d.left;
        if (!right) right = d.right;
      } catch (e) {
        if (live) error = message(e);
      } finally {
        if (live) ready = true;
      }
    })();
    return () => (live = false);
  });

  // Every change of a picker reads the two sides again.
  $effect(() => {
    const l = left;
    const r = right;
    if (!l || !r) return;
    const mine = ++token;
    overview = null;
    files = null;
    counts = {};
    chosen = null;
    error = null;
    void (async () => {
      try {
        const [o, changed] = await Promise.all([backend.syncOverview.get(l, r), backend.git.changes(r, l)]);
        if (mine !== token) return;
        overview = o;
        files = changed;
        chosen = changed[0]?.path ?? null;
        // The bars: one line diff per file, a few at a time.
        const list = changed.slice(0, 80);
        for (let i = 0; i < list.length; i += 8) {
          await Promise.all(
            list.slice(i, i + 8).map(async (f) => {
              try {
                const d = await backend.git.fileDiff(r, l, f.path);
                if (mine === token) counts = { ...counts, [f.path]: countLines(d) };
              } catch {
                /* a file without a diff has no bar */
              }
            }),
          );
          if (mine !== token) return;
        }
      } catch (e) {
        if (mine === token) error = message(e);
      }
    })();
  });

  $effect(() => {
    const path = chosen;
    const l = left;
    const r = right;
    diff = null;
    diffError = null;
    if (!path || !l || !r) return;
    let live = true;
    backend.git
      .fileDiff(r, l, path)
      .then((d) => live && (diff = d))
      .catch((e: unknown) => live && (diffError = message(e)));
    return () => (live = false);
  });

  function swap() {
    [left, right] = [right, left];
  }
</script>

<div class="compare" data-testid="compare-view" data-left={left} data-right={right}>
  <header class="pickers">
    <Select label="Left" bind:value={left} options={choices} data-testid="compare-left" />
    <IconButton icon="sync" label="Swap the two sides" data-testid="compare-swap" onclick={swap} />
    <Select label="Right" bind:value={right} options={choices} data-testid="compare-right" />
  </header>

  {#if error}
    <Banner tone="danger" data-testid="compare-error">{error}</Banner>
  {/if}

  {#if !ready}
    <Skeleton lines={5} label="Loading the branches" />
  {:else if !left || !right}
    <EmptyState icon="compare" title="Choose two branches" text="Pick a branch on each side to see what only one of them has." />
  {:else if same}
    <EmptyState icon="check" title="The same branch" text="Both sides are {left}. Pick another one." />
  {:else if !overview}
    <Skeleton lines={5} label="Comparing" />
  {:else}
    <section class="summary" aria-label="How far apart they are">
      <DivergeDiagram ahead={overview.ahead} behind={overview.behind} upstream={right} branch={left} base={overview.base} touched={overview.touched_both} />
      <p data-testid="compare-summary">
        {#if overview.ahead === 0 && overview.behind === 0}
          {left} and {right} have the same commits.
        {:else}
          <b data-testid="compare-ahead">{plural(overview.ahead, "commit")}</b> only in {left},
          <b data-testid="compare-behind">{plural(overview.behind, "commit")}</b> only in {right}.
        {/if}
      </p>
    </section>

    <div class="columns">
      {#each [{ side: "left", name: left, list: overview.outgoing, total: overview.ahead }, { side: "right", name: right, list: overview.incoming, total: overview.behind }] as col (col.side)}
        <section class="column" data-testid="compare-only-{col.side}" aria-label="Only in {col.name}">
          <h3>Only in {col.name}</h3>
          {#if col.list.length === 0}
            <p class="muted">Nothing: everything here is also on the other side.</p>
          {:else}
            <ul>
              {#each col.list as c (c.id)}
                <li data-testid="compare-commit">
                  <span class="subject">{c.summary}</span>
                  <span class="meta">{c.author} · {ago(now, c.unix)}</span>
                </li>
              {/each}
              {#if hiddenCount(col.total, col.list.length) > 0}
                <li class="meta">+{hiddenCount(col.total, col.list.length)} more</li>
              {/if}
            </ul>
          {/if}
        </section>
      {/each}
    </div>

    <section class="files" aria-label="Files that differ">
      <h3>Files from {right} to {left}</h3>
      {#if files === null}
        <Skeleton lines={3} label="Reading the files" />
      {:else if files.length === 0}
        <p class="muted" data-testid="compare-no-files">No file differs.</p>
      {:else}
        <div class="split">
          <ul class="list" data-testid="compare-files">
            {#each files as f (f.path)}
              {@const c = counts[f.path]}
              {@const w = c ? barWidths(c, largest) : null}
              <li>
                <button type="button" class:chosen={chosen === f.path} aria-pressed={chosen === f.path} data-testid="compare-file" data-path={f.path} onclick={() => (chosen = f.path)}>
                  <span class="path">{f.path.replace(/^\//, "")}</span>
                  {#if c}
                    <span class="nums"><span class="plus">+{c.added}</span> <span class="minus">−{c.removed}</span></span>
                    <span class="bar" aria-hidden="true" data-testid="compare-bar"><i class="add" style:width="{w?.add}%"></i><i class="del" style:width="{w?.del}%"></i></span>
                  {/if}
                </button>
              </li>
            {/each}
          </ul>
          <div class="diff" data-testid="compare-diff">
            <FileDiff {diff} error={diffError} />
          </div>
        </div>
      {/if}
    </section>
  {/if}
</div>

<style>
  .compare {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3, 12px);
    height: 100%;
    min-height: 0;
    padding: var(--rt-space-3, 12px);
    overflow: auto;
  }
  .pickers {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
    align-items: end;
    gap: var(--rt-space-2, 8px);
  }
  .summary {
    display: flex;
    gap: var(--rt-space-4, 16px);
    align-items: center;
  }
  .summary :global(svg) {
    max-width: 260px;
    flex-shrink: 0;
  }
  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: var(--rt-space-3, 12px);
  }
  h3 {
    margin: 0 0 4px;
    font-size: 12px;
    color: var(--rt-fg-muted);
    font-weight: var(--rt-weight-semibold, 600);
  }
  .column ul {
    margin: 0;
    padding: 0;
    list-style: none;
    max-height: 220px;
    overflow: auto;
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md, 6px);
  }
  .column li {
    display: flex;
    justify-content: space-between;
    gap: var(--rt-space-3, 12px);
    padding: 4px 8px;
  }
  .column li + li {
    border-top: 1px solid var(--rt-border);
  }
  .subject {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta,
  .muted {
    color: var(--rt-fg-muted);
    white-space: nowrap;
  }
  .split {
    display: grid;
    grid-template-columns: minmax(220px, 2fr) minmax(0, 3fr);
    gap: var(--rt-space-3, 12px);
    min-height: 200px;
  }
  .list {
    margin: 0;
    padding: 4px;
    list-style: none;
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md, 6px);
    overflow: auto;
    max-height: 420px;
  }
  .list button {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 2px 8px;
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
  .list button:hover {
    background: var(--rt-bg-hover);
  }
  .list button.chosen {
    background: var(--rt-bg-selected);
  }
  .path {
    font-family: var(--rt-font-mono, monospace);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .nums {
    font-variant-numeric: tabular-nums;
    font-size: 12px;
  }
  .plus {
    color: var(--rt-ok-fg, #1a7f37);
  }
  .minus {
    color: var(--rt-danger-fg, #c0392b);
  }
  .bar {
    grid-column: 1 / -1;
    display: flex;
    height: 4px;
    border-radius: 2px;
    overflow: hidden;
    background: transparent;
  }
  .bar i {
    display: block;
    height: 100%;
  }
  .bar .add {
    background: var(--rt-ok, #2da44e);
  }
  .bar .del {
    background: var(--rt-danger, #cf222e);
  }
  .diff {
    min-width: 0;
    overflow: auto;
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md, 6px);
  }
</style>

<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The view "Git LFS" (wave 3, strand E): the patterns `.gitattributes` routes through LFS
     (track a new one, untrack one, each an operation with undo), the LFS files of the index with
     whether their content is here, and "Download" for the missing ones. A file whose object
     could not be downloaded (offline, no access) keeps its pointer; this view says so. -->
<script lang="ts">
  import type { ExtensionGitViewProps } from "@tailor-kit/git-ui";
  import { Badge, Banner, Button, EmptyState, IconButton, Progress, Spinner, TextField } from "@tailor-kit/ui";

  import { lfsStore, missing, progressText, size } from "./lfs-state.svelte";
  import type { AppState } from "../state/app.svelte";

  let { repository, props }: ExtensionGitViewProps = $props();

  const store = $derived(props.app ? lfsStore(props.app as AppState) : null);
  const status = $derived(store?.get(repository) ?? null);
  const absent = $derived(missing(status));
  let pattern = $state("");

  async function track(e: SubmitEvent) {
    e.preventDefault();
    const p = pattern.trim();
    if (!store || !p) return;
    if (await store.track(repository, p)) pattern = "";
  }
</script>

{#if !store}
  <EmptyState icon="file" title="Git LFS" text="Open this view from the Git panel." />
{:else if !status}
  {#if store.error}
    <div class="pad"><Banner tone="warn" title="Git LFS">{store.error}</Banner></div>
  {:else}
    <div class="loading"><Spinner /> <span>Reading LFS files…</span></div>
  {/if}
{:else}
  <div class="lfs" data-testid="lfs-view">
    {#if store.error}
      <div class="pad"><Banner tone="danger" data-testid="lfs-error">{store.error}</Banner></div>
    {/if}
    {#if store.progress}
      <div class="pad" data-testid="lfs-progress">
        <Progress value={store.progress.bytes_done} max={Math.max(1, store.progress.bytes)} label={progressText(store.progress)} />
      </div>
    {/if}

    <section>
      <header class="head">
        <h3>Files</h3>
        {#if absent > 0}
          <span class="muted" data-testid="lfs-missing">
            {absent === 1 ? "1 file is" : `${absent} files are`} only a pointer here: the content was not downloaded.
          </span>
          <Button size="sm" variant="primary" icon="pull" loading={store.busy === "download"} disabled={store.busy !== null} onclick={() => store.download(repository, [])} data-testid="lfs-download-all">Download all</Button>
        {/if}
      </header>
      {#if status.files.length === 0}
        <p class="muted pad">No file in this repository is stored with Git LFS.</p>
      {:else}
        <ul class="files" data-testid="lfs-files">
          {#each status.files as f (f.path)}
            <li data-testid="lfs-file" data-path={f.path} data-here={f.checked_out}>
              <span class="path">{f.path.slice(1)}</span>
              <span class="muted size">{size(f.pointer.size)}</span>
              {#if f.checked_out}
                <Badge value="Downloaded" tone="ok" />
              {:else}
                <Badge value={f.downloaded ? "Not checked out" : "Missing"} tone="warn" />
                <Button size="sm" variant="secondary" icon="pull" disabled={store.busy !== null} onclick={() => store.download(repository, [f.path])} data-testid="lfs-download">Download</Button>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    <section>
      <header class="head"><h3>Tracked patterns</h3></header>
      {#if status.patterns.length === 0}
        <p class="muted pad">No pattern in <code>.gitattributes</code> routes files through Git LFS.</p>
      {:else}
        <ul class="patterns" data-testid="lfs-patterns">
          {#each status.patterns as p (p)}
            <li data-testid="lfs-pattern" data-pattern={p}>
              <code>{p}</code>
              <IconButton icon="close" label={`Stop tracking ${p}`} size="sm" disabled={store.busy !== null} onclick={() => store.untrack(repository, p.replaceAll("[[:space:]]", " "))} data-testid="lfs-untrack" />
            </li>
          {/each}
        </ul>
      {/if}
      <form class="track pad" onsubmit={track}>
        <TextField bind:value={pattern} size="sm" mono placeholder="*.psd" aria-label="Pattern to track" data-testid="lfs-pattern-input" />
        <Button size="sm" type="submit" icon="add" loading={store.busy === "track"} disabled={store.busy !== null || !pattern.trim()} data-testid="lfs-track">Track</Button>
      </form>
      <p class="muted pad hint">
        Tracking adds the pattern to <code>.gitattributes</code> as <code>git lfs track</code> does; new commits of matching files store a pointer, the content goes to the LFS server on push.
      </p>
    </section>

    {#if status.endpoint}
      <p class="muted pad">LFS server: <code data-testid="lfs-endpoint">{status.endpoint}</code></p>
    {/if}
  </div>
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
  .lfs {
    overflow: auto;
    height: 100%;
  }
  .pad {
    padding: var(--rt-space-2) var(--rt-space-5);
  }
  .head {
    display: flex;
    gap: var(--rt-space-3);
    align-items: center;
    padding: var(--rt-space-4) var(--rt-space-5) var(--rt-space-2);
  }
  .head h3 {
    margin: 0;
    font-size: var(--rt-text-base, inherit);
  }
  .muted {
    color: var(--rt-fg-muted);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0 var(--rt-space-5);
  }
  li {
    display: flex;
    gap: var(--rt-space-3);
    align-items: center;
    padding: var(--rt-space-1, 4px) 0;
    border-bottom: 1px solid var(--rt-border);
  }
  .path {
    flex: 1;
    font-family: var(--rt-font-mono);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .size {
    font-variant-numeric: tabular-nums;
  }
  .patterns code {
    flex: 1;
  }
  .track {
    display: flex;
    gap: var(--rt-space-2);
    align-items: center;
    max-width: 420px;
  }
  .hint {
    font-size: var(--rt-text-small);
  }
</style>

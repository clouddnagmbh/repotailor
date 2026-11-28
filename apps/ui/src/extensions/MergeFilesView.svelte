<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<!-- Strand F: the "merge" view of the Git views ("Resolve conflicts" after a pull). The kit draws
     the merge of one file (`text-merge`, line by line) and the conflict of one file; GitTailor
     lists the conflicted files and leads into them. Choosing a side writes the file and the index
     (`GitApi.resolve`); the commit afterwards ends the merge and has an undo, "Stop the merge"
     takes the whole merge back. -->
<script lang="ts">
  import { getGitHost, getGitViews, openGitWizard, type GitResolution } from "@tailor-kit/git-ui";
  import { Banner, Button } from "@tailor-kit/ui";

  import { conflictBannersFor, type ConflictBannerContent } from "../addons";
  import type { AppState } from "../state/app.svelte";

  let { app }: { app: AppState } = $props();

  const host = getGitHost();
  const views = getGitViews();

  let files = $state<string[] | null>(null);
  let merging = $state(false);
  let error = $state<string | null>(null);
  let busy = $state<string | null>(null);

  async function load() {
    try {
      const s = await host.backend.git.status();
      files = s.files.filter((f) => f.state === "conflicted").map((f) => f.path);
      merging = s.merging;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }

  $effect(() => {
    void host.reloadCount;
    void load();
  });

  // Notes of add-ons per conflicted file (none without add-ons).
  let notes = $state<Record<string, { id: string; content: ConflictBannerContent }[]>>({});
  $effect(() => {
    const sources = app.addons.conflictBanners ?? [];
    const paths = files ?? [];
    if (sources.length === 0) return;
    let live = true;
    void Promise.all(paths.map(async (p) => [p, await conflictBannersFor(sources, app, p)] as const)).then((all) => {
      if (live) notes = Object.fromEntries(all);
    });
    return () => (live = false);
  });

  async function resolve(path: string, resolution: GitResolution) {
    busy = path;
    error = null;
    try {
      await host.backend.git.resolve(path, resolution);
      await host.reload();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busy = null;
    }
  }
</script>

<div class="merge-files" data-testid="merge-files">
  {#if error}<Banner tone="danger">{error}</Banner>{/if}
  {#if files === null}
    <p class="muted">Reading the repository…</p>
  {:else if files.length === 0}
    <p data-testid="merge-files-done">
      {merging ? "Every conflict is resolved. Commit to finish the merge." : "There is no merge in progress."}
    </p>
  {:else}
    <p>
      {files.length === 1 ? "This file was" : "These files were"} changed here and on the server. Keep your version, take theirs, or decide line
      by line. The commit afterwards finishes the merge.
    </p>
    <ul>
      {#each files as path (path)}
        <li data-testid="merge-file" data-path={path}>
          <span class="path">{path}</span>
          <span class="buttons">
            <Button size="sm" variant="secondary" data-testid="merge-by-line" onclick={() => views.open({ kind: "text-merge", path })}>Line by line</Button>
            <Button size="sm" variant="secondary" data-testid="merge-use-ours" disabled={busy !== null} onclick={() => resolve(path, "ours")}>Keep mine</Button>
            <Button size="sm" variant="secondary" data-testid="merge-use-theirs" disabled={busy !== null} onclick={() => resolve(path, "theirs")}>Take theirs</Button>
          </span>
          {#each notes[path] ?? [] as note (note.id)}
            <div class="note" data-testid="conflict-banner" data-banner={note.id}>
              <Banner tone={note.content.tone === "warning" ? "warn" : "info"}>
                {note.content.text}
                {#each (note.content.actions ?? []).slice(0, 2) as action (action.label)}
                  <Button size="sm" data-testid="conflict-banner-action" onclick={() => void Promise.resolve(action.run()).catch((e) => (error = e instanceof Error ? e.message : String(e)))}>{action.label}</Button>
                {/each}
              </Banner>
            </div>
          {/each}
        </li>
      {/each}
    </ul>
    <Button size="sm" variant="ghost" data-testid="merge-abort" onclick={() => openGitWizard(host, { kind: "abort" })}>Stop the merge…</Button>
  {/if}
</div>

<style>
  .merge-files {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
    padding: var(--rt-space-6);
  }
  p {
    margin: 0;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-2);
  }
  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--rt-space-3);
    padding: var(--rt-space-2) var(--rt-space-3);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-sm, 4px);
  }
  .path {
    font: var(--rt-font-mono, 12px monospace);
  }
  .note {
    flex-basis: 100%;
  }
  .buttons {
    display: flex;
    gap: var(--rt-space-2);
  }
  .muted {
    color: var(--rt-fg-muted);
  }
</style>

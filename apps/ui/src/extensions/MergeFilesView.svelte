<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The conflict view (wave 8, strand C), the "merge" view of the Git views. It opens by itself when a
     pull, merge, cherry-pick or rebase stops with conflicts. Left: the conflicted files; right: the
     file's blocks with "Mine", "Theirs" and "Both" per block (the kit's `text-merge`). ⌘/Ctrl+Enter
     resolves the file and goes to the next one; after the last one it carries on: the commit of a
     merge with Git's message, or "continue" of a rebase. Choosing a side writes the file and the index
     and is an operation with an undo; "Stop the merge" takes everything back. -->
<script lang="ts">
  import { getGitHost, getGitViews, mergeMessage, openGitWizard, type GitResolution } from "@tailor-kit/git-ui";
  import TextMergeView from "@tailor-kit/git-ui/conflict/TextMergeView.svelte";
  import type { GitOperation } from "@tailor-kit/git-ui/types";
  import { Banner, Button, TextArea } from "@tailor-kit/ui";

  import { conflictBannersFor, type ConflictBannerContent } from "../addons";
  import type { AppState } from "../state/app.svelte";

  let { app }: { app: AppState } = $props();

  const host = getGitHost();
  const views = getGitViews();

  let files = $state<string[] | null>(null);
  let operation = $state<GitOperation | null>(null);
  let merging = $state(false);
  let error = $state<string | null>(null);
  let busy = $state<string | null>(null);
  let current = $state<string | null>(null);
  let finish = $state<{ message: string } | null>(null);
  let done = $state<string | null>(null);

  const kind = $derived(operation === "rebase" ? "rebase" : operation === "cherry-pick" ? "cherry-pick" : operation === "revert" ? "revert" : "merge");

  async function load() {
    try {
      const git = host.backend.git;
      const [s, copy] = await Promise.all([git.status(), git.workingCopy()]);
      files = s.files.filter((f) => f.state === "conflicted").map((f) => f.path);
      merging = s.merging;
      operation = copy.operation ?? (s.merging ? "merge" : null);
      if (current === null || !files.includes(current)) current = files[0] ?? null;
      if (files.length === 0 && finish === null && operation !== null && operation !== "rebase") finish = { message: mergeMessage(s) };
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

  async function resolveWhole(path: string, resolution: GitResolution) {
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

  /** Continues after the last file: a merge commit with the message, or `continue` of a rebase. */
  async function carryOn(message: string) {
    busy = "continue";
    error = null;
    try {
      if (operation === "rebase") {
        const out = await app.backend.rebase.continue(message.trim() === "" ? undefined : message);
        done = out.stopped ? "The rebase stopped again: resolve the next conflicts." : "The rebase is finished.";
      } else {
        // The files the merge changed go with the commit, as the commit box always did.
        const paths = (await host.backend.git.status()).files.map((f) => f.path.replace(/^\//, ""));
        await host.backend.git.commit(message, paths);
        done = "The merge is finished.";
      }
      finish = null;
      await app.reload();
      await load();
      if ((files ?? []).length === 0) views.close();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busy = null;
    }
  }

  /** A file is resolved (key or button): reads again, goes to the next file; after the last one the
   *  key carries on at once, the button offers the message first. */
  async function resolved(path: string, via: "key" | "button") {
    await host.reload();
    await load();
    const left = files ?? [];
    if (left.length > 0) {
      current = left.find((p) => p > path) ?? left[0] ?? null;
      return;
    }
    if (via === "key" && finish) await carryOn(finish.message);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Enter" && (e.metaKey || e.ctrlKey) && finish && (files ?? []).length === 0 && !busy) {
      e.preventDefault();
      void carryOn(finish.message);
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="merge-files" data-testid="merge-files" {onkeydown}>
  {#if error}<Banner tone="danger" dismissible dismissLabel="Dismiss" ondismiss={() => (error = null)}>{error}</Banner>{/if}
  {#if files === null}
    <p class="muted pad">Reading the repository…</p>
  {:else if files.length === 0}
    <div class="finish" data-testid="merge-files-done">
      {#if finish}
        <p><strong>Every conflict is resolved.</strong> {kind === "rebase" ? "Continue the rebase." : "One commit finishes the merge."}</p>
        <TextArea aria-label="Merge message" data-testid="merge-continue-message" rows={3} bind:value={finish.message} />
        <div>
          <Button variant="primary" data-testid="merge-continue" disabled={busy !== null || finish.message.trim() === ""} onclick={() => carryOn(finish!.message)}>Continue</Button>
          <span class="muted">⌘/Ctrl+Enter</span>
        </div>
      {:else if operation === "rebase"}
        <p><strong>Every conflict is resolved.</strong></p>
        <Button variant="primary" data-testid="merge-continue" disabled={busy !== null} onclick={() => carryOn("")}>Continue the rebase</Button>
      {:else}
        <p>{done ?? (merging ? "Every conflict is resolved. Commit to finish." : "There is no conflict to resolve.")}</p>
      {/if}
    </div>
  {:else}
    <div class="grid">
      <aside aria-label="Files with conflicts">
        <h3>{files.length} {files.length === 1 ? "file" : "files"} with conflicts</h3>
        <ul>
          {#each files as path (path)}
            <li data-testid="merge-file" data-path={path} class:selected={path === current}>
              <button type="button" class="path" data-testid="merge-pick" onclick={() => (current = path)}>{path}</button>
              <span class="buttons">
                <Button size="sm" variant="ghost" data-testid="merge-by-line" onclick={() => (current = path)}>Line by line</Button>
                <Button size="sm" variant="ghost" data-testid="merge-use-ours" disabled={busy !== null} onclick={() => resolveWhole(path, "ours")}>Keep mine</Button>
                <Button size="sm" variant="ghost" data-testid="merge-use-theirs" disabled={busy !== null} onclick={() => resolveWhole(path, "theirs")}>Take theirs</Button>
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
        <Button size="sm" variant="ghost" data-testid="merge-abort" onclick={() => openGitWizard(host, { kind: "abort" })}>Stop the {kind}…</Button>
      </aside>
      <section class="detail">
        {#if current}
          {#key current}
            <TextMergeView path={current} keys header={false} onclose={() => views.close()} onresolved={resolved} />
          {/key}
        {/if}
      </section>
    </div>
  {/if}
</div>

<style>
  .merge-files {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
    height: 100%;
    min-height: 0;
  }
  .pad {
    padding: var(--rt-space-6);
  }
  .grid {
    display: grid;
    grid-template-columns: minmax(260px, 340px) minmax(0, 1fr);
    flex: 1;
    min-height: 0;
  }
  aside {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
    padding: var(--rt-space-5);
    border-right: 1px solid var(--rt-border);
    overflow: auto;
  }
  h3 {
    margin: 0;
    font: var(--rt-font-caption);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--rt-fg-muted);
  }
  .detail {
    min-width: 0;
    min-height: 0;
    overflow: auto;
  }
  .finish {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-4);
    padding: var(--rt-space-6);
    max-width: 560px;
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
    flex-direction: column;
    gap: var(--rt-space-2);
    padding: var(--rt-space-2) var(--rt-space-3);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-sm, 4px);
  }
  li.selected {
    border-color: var(--rt-accent-solid);
    background: var(--rt-accent-subtle);
  }
  .path {
    border: 0;
    background: none;
    padding: 0;
    color: inherit;
    text-align: left;
    cursor: pointer;
    font: var(--rt-font-mono, 12px monospace);
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--rt-space-1);
  }
  .muted {
    color: var(--rt-fg-muted);
  }
</style>

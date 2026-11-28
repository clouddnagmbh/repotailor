<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The changes view, the default of the main area while the working tree has changes: on the left the
     files (Conflicts / Staged / Changes) with the commit box below, on the right the diff of the
     selected file, inline, with a box per hunk and per line. A click or the arrow keys pick a file;
     there is no modal. -->
<script lang="ts">
  import { ExtensionGitHint, getGitHost } from "@tailor-kit/git-ui";
  import { Banner, Button, Skeleton } from "@tailor-kit/ui";
  import { onMount, untrack } from "svelte";

  import type { AppState } from "../state/app.svelte";
  import { getGitViews } from "@tailor-kit/git-ui";
  import { changesFor } from "./changes.svelte";
  import CommitBox from "./CommitBox.svelte";
  import FileList from "./FileList.svelte";
  import InlineDiff from "./InlineDiff.svelte";

  let { app }: { app: AppState } = $props();

  // svelte-ignore state_referenced_locally
  const s = changesFor(app);
  const views = getGitViews();
  const host = getGitHost();

  // Reading again is the state's own job (it follows the app); a view that comes back looks once more.
  onMount(() => untrack(() => void s.refresh()));

  const hint = $derived({
    place: "git" as const,
    repository: app.activeTab?.id ?? "",
    view: "changes" as const,
    hunks: s.diff.unstaged?.diff.hunks.length ?? 0,
  });
  const operation = $derived(s.copy?.operation ?? null);

  /** ↑/↓ walk the files when nothing else has the keys (the focus is on the page, not in a field). */
  function onkeydown(e: KeyboardEvent): void {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || e.shiftKey) return;
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const t = e.target as HTMLElement | null;
    if (!t || t.closest("input, textarea, select, button, [role='menu'], [role='listbox'], [role='dialog'], [contenteditable='true']")) return;
    if (t !== document.body && !t.closest('[data-testid="changes-workspace"]')) return;
    e.preventDefault();
    s.move(e.key === "ArrowDown" ? 1 : -1);
  }
</script>

<svelte:window {onkeydown} />

<div class="workspace" data-testid="changes-workspace" data-host={host.backend.kind}>
  {#if s.loadError}
    <div class="note"><Banner tone="danger" title="Cannot read the repository" data-testid="changes-error">{s.loadError}</Banner></div>
  {:else if s.copy === null}
    <div class="note"><Skeleton lines={5} label="Reading the changes" /></div>
  {:else}
    <div class="left">
      <div class="hint"><ExtensionGitHint target={hint} /></div>
      {#if operation}
        <div class="op" data-testid="changes-operation">
          <Banner tone={s.conflicted.length > 0 ? "danger" : "info"} title={s.conflicted.length > 0 ? `A ${operation.replace("-", " ")} needs your decision` : `A ${operation.replace("-", " ")} is almost done`}>
            {#if s.conflicted.length > 0}
              {s.conflicted.length} {s.conflicted.length === 1 ? "file has" : "files have"} a conflict.
              <Button size="sm" variant="primary" icon="merge" data-testid="git-resolve" onclick={() => views.open({ kind: "merge" })}>Resolve conflicts</Button>
            {:else}
              Every conflict is resolved. Commit to finish.
            {/if}
          </Banner>
        </div>
      {/if}
      <FileList state={s} />
      <CommitBox {app} state={s} />
    </div>
    <div class="right">
      <InlineDiff state={s} />
    </div>
  {/if}
</div>

<style>
  /* The column is narrow: the hint's buttons go under its text instead of squeezing it. */
  .hint :global(.rt-banner) {
    flex-wrap: wrap;
  }
  .hint :global(.rt-banner .content) {
    flex: 1 1 calc(100% - 3rem);
  }
  .hint :global(.rt-banner .actions) {
    flex-wrap: wrap;
    margin: var(--rt-space-1) 0 0 calc(16px + var(--rt-space-4));
  }
  .workspace {
    display: grid;
    grid-template-columns: minmax(300px, 380px) minmax(0, 1fr);
    height: 100%;
    min-height: 0;
    background: var(--rt-surface-1);
  }
  .left {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    border-right: 1px solid var(--rt-border);
    background: var(--rt-surface-1);
  }
  .right {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
  }
  .note {
    grid-column: 1 / -1;
    padding: var(--rt-space-6);
  }
  .op {
    padding: var(--rt-space-4) var(--rt-space-5) 0;
  }
</style>

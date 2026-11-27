<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<!-- The staging list that replaces the commit form's file list while "stage first" is on: one row per
     changed file with its stage state (nothing, some of it, all of it). The checkbox stages or
     unstages the whole file; the name opens the view where hunks and single lines are chosen. -->
<script lang="ts">
  import type { GitWorkingCopy } from "@tailor-kit/git-ui/types";

  import { stageState, type StageState } from "./model";
  import { openStagingView, stagingGit } from "./state.svelte";

  let {
    workingCopy,
    refresh,
  }: { ctx?: unknown; repository?: string; workingCopy: GitWorkingCopy; refresh: () => Promise<void> } = $props();

  let states = $state<Record<string, StageState>>({});
  let error = $state<string | null>(null);

  async function read(): Promise<void> {
    const git = stagingGit();
    const next: Record<string, StageState> = {};
    for (const f of workingCopy.files) {
      try {
        const [staged, rest] = await Promise.all([git.indexDiff(f.path, "staged"), git.indexDiff(f.path, "unstaged")]);
        next[f.path] = stageState(staged.diff, rest.diff);
      } catch {
        // A conflicted file has no sides to show: it counts as not staged.
        next[f.path] = "none";
      }
    }
    states = next;
  }

  $effect(() => {
    void workingCopy;
    void read();
  });

  async function toggle(path: string, to: boolean): Promise<void> {
    error = null;
    try {
      const git = stagingGit();
      await (to ? git.stage([path]) : git.unstage([path]));
      await refresh();
      await read();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }
</script>

<ul class="files" aria-label="Changes to stage">
  {#each workingCopy.files as f (f.path)}
    {@const s = states[f.path] ?? "none"}
    <li data-testid="staging-file" data-path={f.path} data-stage={s}>
      <input
        type="checkbox"
        data-testid="staging-file-check"
        aria-label="Stage {f.path}"
        checked={s === "all"}
        indeterminate={s === "some"}
        onchange={(e) => toggle(f.path, (e.currentTarget as HTMLInputElement).checked)}
      />
      <button class="name" data-testid="staging-file-open" title="Choose lines of {f.path}" onclick={() => openStagingView(f.path)}>{f.path}</button>
      <span class="chip" data-s={s}>{s === "all" ? "staged" : s === "some" ? "partly staged" : f.state}</span>
    </li>
  {/each}
</ul>
{#if error}<p class="error" role="alert" data-testid="staging-error">{error}</p>{/if}

<style>
  .files {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  li {
    display: flex;
    align-items: center;
    gap: var(--rt-space-3);
    font-size: var(--rt-text-small);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: left;
    background: none;
    border: 0;
    color: var(--rt-fg);
    cursor: pointer;
    padding: 2px 0;
  }
  .name:hover {
    text-decoration: underline;
  }
  .chip {
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-caption);
  }
  .chip[data-s="all"] {
    color: var(--rt-ok-fg);
  }
  .chip[data-s="some"] {
    color: var(--rt-warn-fg);
  }
  .error {
    color: var(--rt-danger);
    font-size: var(--rt-text-small);
    margin: var(--rt-space-2) 0 0;
  }
</style>

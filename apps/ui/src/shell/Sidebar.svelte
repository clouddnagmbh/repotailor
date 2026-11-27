<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<script lang="ts">
  import GitPanel from "@tailor-kit/git-ui/GitPanel.svelte";

  import type { RepoTab } from "../commands/types";
  import SubmodulesSection from "../submodules/SubmodulesSection.svelte";
  import type { AppState } from "../state/app.svelte";
  import type { WorkspaceState } from "./workspace.svelte";

  let { app, ws, tab }: { app: AppState; ws: WorkspaceState; tab: RepoTab } = $props();

  const local = $derived(ws.refs.filter((r) => r.kind === "local"));
  const remote = $derived(ws.refs.filter((r) => r.kind === "remote"));
  const tags = $derived(ws.refs.filter((r) => r.kind === "tag"));
  const name = (path: string) => path.split(/[/\\]/).filter(Boolean).pop() ?? path;
</script>

<nav class="sidebar" aria-label="Repository">
  <header>
    <strong>{tab.name}</strong>
    <span class="location">{tab.location}</span>
  </header>
  <!-- A clone made in the panel opens like any folder; `key` re-reads the panel per repository. -->
  {#key tab.id}
    <GitPanel onopen={(info) => app.open(info.location)} />
  {/key}
  <section class="list" aria-label="Branches" data-testid="sidebar-branches">
    <h2>Branches</h2>
    <ul>
      {#each local as r (r.full)}
        <li class:current={r.current} data-testid="sidebar-item">
          <span class="main-text">{r.name}</span>
          {#if r.current}<span class="tag">current</span>{/if}
          {#if r.upstream}<span class="tag">{r.upstream}</span>{/if}
        </li>
      {/each}
      {#each remote as r (r.full)}
        <li class="muted" data-testid="sidebar-item"><span class="main-text">{r.name}</span><span class="tag">remote</span></li>
      {/each}
      {#if local.length + remote.length === 0}<li class="none">No branches yet</li>{/if}
    </ul>
  </section>
  <section class="list" aria-label="Remotes" data-testid="sidebar-remotes">
    <h2>Remotes</h2>
    <ul>
      {#each ws.remotes as r (r.name)}
        <li data-testid="sidebar-item" title={r.url}><span class="main-text">{r.name}</span><span class="tag url">{r.url}</span></li>
      {:else}
        <li class="none">No remote</li>
      {/each}
    </ul>
  </section>
  <section class="list" aria-label="Tags" data-testid="sidebar-tags">
    <h2>Tags</h2>
    <ul>
      {#each tags as r (r.full)}
        <li data-testid="sidebar-item"><span class="main-text">{r.name}</span></li>
      {:else}
        <li class="none">No tags</li>
      {/each}
    </ul>
  </section>
  <section class="list" aria-label="Stashes" data-testid="sidebar-stashes">
    <h2>Stashes</h2>
    <ul>
      {#each ws.stashes as st (st.index)}
        <li data-testid="sidebar-item" title={st.message}><span class="main-text">{st.message}</span>{#if st.branch}<span class="tag">{st.branch}</span>{/if}</li>
      {:else}
        <li class="none">No stashes</li>
      {/each}
    </ul>
  </section>
  <SubmodulesSection {app} {tab} />
  <section class="list worktrees" aria-label="Worktrees" data-testid="worktrees">
    <h2>Worktrees</h2>
    <ul>
      {#each ws.worktrees as w (w.path)}
        <li class:current={w.path === tab.id} data-testid="sidebar-item">
          <button
            disabled={w.missing}
            aria-current={w.path === tab.id ? "true" : undefined}
            title={w.missing ? `${w.path} is gone (git worktree prune removes the entry)` : w.path}
            onclick={() => app.open(w.path)}
          >
            <span class="main-text">{name(w.path)}</span>
            <span class="tag">{w.branch ?? `detached ${w.head.slice(0, 7)}`}</span>
            {#if w.main}<span class="tag">main</span>{/if}
            {#if w.locked}<span class="tag">locked</span>{/if}
            {#if w.missing}<span class="tag">missing</span>{/if}
          </button>
        </li>
      {/each}
    </ul>
  </section>
</nav>

<style>
  .sidebar {
    background: var(--rt-bg-panel);
    border-right: 1px solid var(--rt-border);
    overflow-y: auto;
    padding: var(--rt-space-4) 0;
  }
  header {
    display: flex;
    flex-direction: column;
    padding: 0 var(--rt-space-5) var(--rt-space-4);
  }
  .list {
    padding: var(--rt-space-4) var(--rt-space-5) 0;
    border-top: 1px solid var(--rt-border);
    margin-top: var(--rt-space-4);
  }
  h2 {
    font-size: var(--rt-text-small);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--rt-fg-muted);
    margin: 0 0 var(--rt-space-3);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    display: flex;
    gap: var(--rt-space-3);
    align-items: baseline;
    padding: var(--rt-space-2) var(--rt-space-3);
    min-width: 0;
  }
  li.current {
    font-weight: 600;
  }
  li.muted,
  .none {
    color: var(--rt-fg-muted);
  }
  .main-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tag {
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
    font-weight: 400;
  }
  .url {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .worktrees li {
    padding: 0;
  }
  .worktrees button {
    display: flex;
    gap: var(--rt-space-3);
    align-items: baseline;
    width: 100%;
    text-align: left;
    border: none;
    background: none;
    padding: var(--rt-space-2) var(--rt-space-3);
    border-radius: var(--rt-radius-md);
    color: var(--rt-fg);
    font: inherit;
  }
  .worktrees button:hover:not(:disabled) {
    background: var(--rt-bg-hover);
  }
  .worktrees button:disabled {
    color: var(--rt-fg-muted);
  }
  .location {
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>

<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 3, strand D: the section "Submodules" of the sidebar. Every submodule (nested ones
     indented) with its state as `git submodule status` has it; open it as a tab of its own,
     initialize it, or record its new commits in this repository (one commit, with undo). -->
<script lang="ts">
  import { untrack } from "svelte";

  import type { RepoTab } from "../commands/types";
  import type { AppState } from "../state/app.svelte";
  import { stateLabel, SubmodulesStore } from "./state.svelte";

  let { app, tab }: { app: AppState; tab: RepoTab } = $props();

  // One store for the app (the sidebar stays while tabs change).
  const store = untrack(() => new SubmodulesStore(app));
  $effect(() => {
    void tab.id;
    void app.reloadCount;
    void store.load();
  });
</script>

{#if store.rows.length > 0 || store.error}
  <section class="list submodules" aria-label="Submodules" data-testid="sidebar-submodules">
    <h2>Submodules</h2>
    {#if store.error}<p class="none">{store.error}</p>{/if}
    <ul>
      {#each store.rows as row (row.info.path)}
        {@const s = row.info}
        <li data-testid="submodule-row" data-path={s.path} data-state={s.state} style:padding-left={`${row.depth * 12}px`}>
          <button class="name" disabled={s.state === "uninitialized"} title={s.state === "uninitialized" ? "Initialize it first" : `Open ${s.path} as a tab`} onclick={() => store.open(s)}>
            <span class="main-text">{s.path.split("/").pop()}</span>
            <span class="tag" data-testid="submodule-state">{stateLabel(s.state)}</span>
          </button>
          {#if s.state === "uninitialized"}
            <button class="act" disabled={store.busy} data-testid="submodule-init" onclick={() => store.initialize(s)}>Initialize</button>
          {:else if s.state === "other-commit" && row.depth === 0}
            <button class="act" disabled={store.busy} data-testid="submodule-commit" title="Commit the checked-out commit as the new pointer" onclick={() => store.commitPointer(s)}>Commit pointer</button>
          {/if}
        </li>
      {/each}
    </ul>
    {#if store.notice}
      <p class="notice" class:danger={store.notice.tone === "danger"} role="status" data-testid="submodule-notice">{store.notice.text}</p>
    {/if}
  </section>
{/if}

<style>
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
    gap: var(--rt-space-2);
    align-items: center;
    min-width: 0;
  }
  button {
    border: none;
    background: none;
    font: inherit;
    color: var(--rt-fg);
    border-radius: var(--rt-radius-md);
    padding: var(--rt-space-2) var(--rt-space-3);
  }
  button:hover:not(:disabled) {
    background: var(--rt-bg-hover);
  }
  button:disabled {
    color: var(--rt-fg-muted);
  }
  .name {
    display: flex;
    gap: var(--rt-space-3);
    align-items: baseline;
    flex: 1;
    min-width: 0;
    text-align: left;
  }
  .act {
    color: var(--rt-accent, var(--rt-fg));
    font-size: var(--rt-text-small);
    white-space: nowrap;
  }
  .main-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tag,
  .none {
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
  }
  .notice {
    font-size: var(--rt-text-small);
    color: var(--rt-fg-muted);
    margin: var(--rt-space-2) var(--rt-space-3) 0;
  }
  .notice.danger {
    color: var(--rt-danger, var(--rt-fg));
  }
</style>

<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 3, strand D: the view "Submodules and worktrees". Submodules: update all (recursive,
     initializing new ones), add one, remove one (its checkout is kept in a snapshot). Sparse
     checkout in cone mode: the folders to check out, or all files again. Linked worktrees: add
     one (an existing or a new branch; it opens as a tab), remove one (its changes are kept in a
     snapshot). Every change is one operation with undo. -->
<script lang="ts">
  import type { ExtensionGitViewProps } from "@tailor-kit/git-ui";
  import { Banner, Button, TextArea, TextField } from "@tailor-kit/ui";

  import type { SparseCheckout, WorktreeInfo } from "../commands/types";
  import type { AppState } from "../state/app.svelte";
  import { stateLabel, SubmodulesStore } from "./state.svelte";

  let { repository, props }: ExtensionGitViewProps = $props();
  const app = $derived(props.app as AppState | undefined);
  let store = $state<SubmodulesStore | null>(null);
  let sparse = $state<SparseCheckout | null>(null);
  let folders = $state("");
  let worktrees = $state<WorktreeInfo[]>([]);
  let url = $state("");
  let path = $state("");
  let branch = $state("");
  let wtPath = $state("");
  let wtBranch = $state("");
  let wtNew = $state("");
  let confirm = $state<string | null>(null);

  $effect(() => {
    if (!app) return;
    if (!store) store = new SubmodulesStore(app);
    void repository;
    void app.reloadCount;
    void store.load(true);
    void app.backend.submodules
      .sparse()
      .then((s) => {
        sparse = s;
        folders = s.cone ? s.patterns.join("\n") : "";
      })
      .catch(() => (sparse = null));
    void app.backend.workspace
      .worktrees(repository)
      .then((w) => (worktrees = w))
      .catch(() => (worktrees = []));
  });

  const dirs = $derived(
    folders
      .split(/\n|,/)
      .map((f) => f.trim())
      .filter(Boolean),
  );

  async function add(): Promise<void> {
    if (!store || !app) return;
    const a = app;
    const ok = await store.write(() => a.backend.submodules.add({ url: url.trim(), path: path.trim(), ...(branch.trim() ? { branch: branch.trim() } : {}) }));
    if (ok) url = path = branch = "";
  }

  async function addWorktree(): Promise<void> {
    if (!store || !app) return;
    const a = app;
    const req = { path: wtPath.trim(), branch: wtBranch.trim(), ...(wtNew.trim() ? { new_branch: wtNew.trim() } : {}) };
    let made: WorktreeInfo | null = null;
    const ok = await store.write(async () => {
      made = await a.backend.submodules.addWorktree(req);
      return { message: `Added the worktree ${made.path}` };
    });
    if (ok && made) {
      wtPath = wtBranch = wtNew = "";
      await a.open((made as WorktreeInfo).path);
    }
  }

  function nameOf(w: WorktreeInfo): string {
    return w.path.split(/[\\/]/).filter(Boolean).pop() ?? w.path;
  }
</script>

{#if !app || !store}
  <p class="pad">Open this view from the repository's actions.</p>
{:else}
  {@const s = store}
  {@const a = app}
  <div class="pad" data-testid="submodules-view">
    {#if s.notice}
      <Banner tone={s.notice.tone === "ok" ? "ok" : "danger"}><span data-testid="manage-notice">{s.notice.text}</span></Banner>
    {/if}

    <section aria-label="Submodules">
      <h2>Submodules</h2>
      {#if s.error}<p class="muted">{s.error}</p>{/if}
      <ul>
        {#each s.rows as row (row.info.path)}
          <li style:padding-left={`${row.depth * 16}px`} data-testid="manage-submodule" data-path={row.info.path}>
            <code>{row.info.path}</code>
            <span class="muted">{stateLabel(row.info.state)}</span>
            <span class="muted url" title={row.info.url}>{row.info.url}</span>
            {#if row.depth === 0}
              {#if confirm === row.info.path}
                <span class="muted">Its checkout is kept in a snapshot.</span>
                <Button size="sm" variant="danger" disabled={s.busy} onclick={() => s.write(() => a.backend.submodules.remove(row.info.path)).then(() => (confirm = null))}>Remove</Button>
                <Button size="sm" variant="ghost" onclick={() => (confirm = null)}>Cancel</Button>
              {:else}
                <Button size="sm" variant="ghost" onclick={() => (confirm = row.info.path)}>Remove…</Button>
              {/if}
            {/if}
          </li>
        {:else}
          <li class="muted">No submodules</li>
        {/each}
      </ul>
      <div class="row">
        <Button size="sm" disabled={s.busy || s.rows.length === 0} onclick={() => s.updateAll()}>Update all (recursive)</Button>
      </div>
      <form
        class="form"
        onsubmit={(e) => {
          e.preventDefault();
          void add();
        }}
      >
        <TextField label="Repository address" bind:value={url} placeholder="https://… or git@…" />
        <TextField label="Folder" bind:value={path} placeholder="/libs/name" />
        <TextField label="Branch (optional)" bind:value={branch} />
        <Button type="submit" size="sm" variant="primary" disabled={s.busy || !url.trim() || !path.trim()}>Add submodule</Button>
      </form>
    </section>

    <section aria-label="Sparse checkout">
      <h2>Sparse checkout</h2>
      {#if sparse && sparse.enabled && !sparse.cone}
        <p class="muted">This working tree uses patterns that are no cone; RepoTailor shows them but does not change them.</p>
        <pre>{sparse.patterns.join("\n")}</pre>
      {:else}
        <p class="muted">{sparse?.enabled ? "Only these folders (and the files at the top) are checked out." : "All files are checked out."}</p>
        <TextArea label="Folders, one per line" bind:value={folders} rows={4} />
        <div class="row">
          <Button size="sm" variant="primary" disabled={s.busy} onclick={() => s.write(() => a.backend.submodules.setSparse({ enabled: true, cone: true, patterns: dirs }))}>Check out only these folders</Button>
          {#if sparse?.enabled}
            <Button size="sm" disabled={s.busy} onclick={() => s.write(() => a.backend.submodules.setSparse({ enabled: false, cone: true, patterns: [] }))}>Check out all files</Button>
          {/if}
        </div>
      {/if}
    </section>

    <section aria-label="Worktrees">
      <h2>Worktrees</h2>
      <ul>
        {#each worktrees as w (w.path)}
          <li data-testid="manage-worktree">
            <code>{w.path}</code>
            <span class="muted">{w.branch ?? `detached ${w.head.slice(0, 7)}`}</span>
            {#if !w.main && w.path !== repository}
              {#if confirm === w.path}
                <span class="muted">Its changes are kept in a snapshot.</span>
                <Button size="sm" variant="danger" disabled={s.busy} onclick={() => s.write(() => a.backend.submodules.removeWorktree(nameOf(w), true)).then(() => (confirm = null))}>Remove</Button>
                <Button size="sm" variant="ghost" onclick={() => (confirm = null)}>Cancel</Button>
              {:else}
                <Button size="sm" variant="ghost" onclick={() => (confirm = w.path)}>Remove…</Button>
              {/if}
            {/if}
          </li>
        {/each}
      </ul>
      <form
        class="form"
        onsubmit={(e) => {
          e.preventDefault();
          void addWorktree();
        }}
      >
        <TextField label="Folder (absolute)" bind:value={wtPath} />
        <TextField label="Branch, or where the new branch starts" bind:value={wtBranch} placeholder="main" />
        <TextField label="New branch (optional)" bind:value={wtNew} />
        <Button type="submit" size="sm" variant="primary" disabled={s.busy || !wtPath.trim() || !wtBranch.trim()}>Add worktree</Button>
      </form>
    </section>
  </div>
{/if}

<style>
  .pad {
    padding: var(--rt-space-5);
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-5);
    overflow-y: auto;
  }
  h2 {
    font-size: var(--rt-text-base, 1rem);
    margin: 0 0 var(--rt-space-3);
  }
  ul {
    list-style: none;
    margin: 0 0 var(--rt-space-3);
    padding: 0;
  }
  li {
    display: flex;
    gap: var(--rt-space-3);
    align-items: center;
    padding: var(--rt-space-2) 0;
    min-width: 0;
  }
  .muted {
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
  }
  .url {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .row {
    display: flex;
    gap: var(--rt-space-3);
    margin-bottom: var(--rt-space-3);
  }
  .form {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: var(--rt-space-3);
    align-items: end;
    max-width: 760px;
  }
</style>

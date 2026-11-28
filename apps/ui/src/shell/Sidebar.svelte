<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 8, strand A: the sidebar is navigation and references only: a filter, the rows Working
     copy / History / Files, and the references as a tree (local and remote branches, tags,
     parked changes, stashes, pull requests, worktrees, submodules). No form, no tiles, no mini
     graph: what you do with a change happens in the main area (docs/wellen/welle-8.md, 3.1).
     Click selects (the inspector follows), double click switches, the menu and the context menu
     list what the extensions offer on that reference. -->
<script lang="ts">
  import { getGitHost, getGitViews, gitActionEntries, openGitWizard } from "@tailor-kit/git-ui";
  import type { GitRef } from "@tailor-kit/git-ui/types";
  import { Icon, Menu, type MenuEntry } from "@tailor-kit/ui";
  import { untrack } from "svelte";

  import type { RepoTab } from "../commands/types";
  import SubmodulesSection from "../submodules/SubmodulesSection.svelte";
  import type { AppState } from "../state/app.svelte";
  import EmptyState from "./EmptyState.svelte";
  import type { ShellViews } from "./nav-controller.svelte";
  import { showsChanges } from "../workspace/register";
  import { switchBranch } from "./branch-actions";
  import { buildTree, countRefs, filterTree, type TreeNode } from "./ref-tree";
  import SidebarSection from "./SidebarSection.svelte";
  import type { WorkspaceState } from "./workspace.svelte";

  let { app, ws, tab }: { app: AppState; ws: WorkspaceState; tab: RepoTab } = $props();

  const host = getGitHost();
  const views = getGitViews() as ShellViews;
  const name = (path: string) => path.split(/[/\\]/).filter(Boolean).pop() ?? path;

  let query = $state("");
  const q = $derived(query.trim().toLowerCase());
  const filtering = $derived(q !== "");

  /** Folders the user closed, by section and key; sections the user closed. */
  let closedFolders = $state<Record<string, true>>({});
  let openSections = $state<Record<string, boolean>>({ branches: true, remotes: true, tags: false, parked: true, stashes: true, pulls: true, worktrees: true });

  const local = $derived(ws.refs.filter((r) => r.kind === "local"));
  const remote = $derived(ws.refs.filter((r) => r.kind === "remote"));
  const tags = $derived(ws.refs.filter((r) => r.kind === "tag"));
  const localTree = $derived(filterTree(buildTree(local), query));
  const remoteTree = $derived(filterTree(buildTree(remote), query));
  const tagTree = $derived(filterTree(buildTree(tags), query));
  const parkedBy = $derived(new Map(ws.parked.map((p) => [p.branch, p])));
  const stashes = $derived(ws.stashes.filter((s) => !filtering || `${s.message} ${s.branch ?? ""}`.toLowerCase().includes(q)));
  const parked = $derived(ws.parked.filter((p) => !filtering || p.branch.toLowerCase().includes(q)));
  const pulls = $derived(ws.pulls.filter((p) => !filtering || `${p.title} ${p.author} #${p.number}`.toLowerCase().includes(q)));
  const worktrees = $derived(ws.worktrees.filter((w) => !filtering || `${name(w.path)} ${w.branch ?? ""}`.toLowerCase().includes(q)));
  const current = $derived(ws.refs.find((r) => r.kind === "local" && r.current));

  // The two default views of the main area (the changes while there are some, else the history)
  // are what no open view means; the rows select them by closing the open view.
  const rowOpen = (kind: "changes" | "graph" | "file") => {
    const v = views.current;
    if (v === null) return kind === "changes" ? showsChanges(app) : kind === "graph" ? !showsChanges(app) : false;
    return v.kind === kind && (v.kind !== "file" || v.path === "/");
  };
  const openChanges = () => (showsChanges(app) ? views.reset() : views.open({ kind: "changes" }));
  const openHistory = () => views.open({ kind: "graph" });
  const openFiles = () => views.open({ kind: "file", path: "/" });

  // Menu of a reference (hover button, context menu, the key `Menu`).
  let menu = $state<{ ref: GitRef; anchor: HTMLElement | { x: number; y: number } } | null>(null);
  let menuOpen = $state(false);
  const fail = (message: string) => host.notifyError(message);
  const entries = $derived.by<MenuEntry[]>(() => {
    if (!menu) return [];
    const ref = menu.ref;
    const out: MenuEntry[] = [];
    if (ref.kind !== "tag" && !ref.current) {
      out.push({ id: "switch", label: "Switch to this branch", icon: "branch", run: () => switchBranch(host, ref.name) });
    }
    out.push(...gitActionEntries(host.extensions, { kind: "ref", repository: tab.id, ref: ref.full }, fail));
    return out;
  });
  function openMenu(ref: GitRef, anchor: HTMLElement | { x: number; y: number }) {
    menu = { ref, anchor };
    menuOpen = true;
  }

  function select(ref: GitRef) {
    app.select({ ref: ref.full });
  }

  /** Arrow keys move through the rows; Enter on a row activates it (a button does by itself). */
  function keydown(e: KeyboardEvent) {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    if ((e.target as HTMLElement).closest("input")) {
      if (e.key === "ArrowDown") {
        const first = (e.currentTarget as HTMLElement).querySelector<HTMLElement>("button.row, button.head");
        if (first) {
          e.preventDefault();
          first.focus();
        }
      }
      return;
    }
    const rows = [...(e.currentTarget as HTMLElement).querySelectorAll<HTMLElement>("button.row, button.head")].filter((b) => b.offsetParent !== null && !(b as HTMLButtonElement).disabled);
    const i = rows.indexOf(document.activeElement as HTMLElement);
    if (i < 0) return;
    e.preventDefault();
    rows[Math.max(0, Math.min(rows.length - 1, i + (e.key === "ArrowDown" ? 1 : -1)))]?.focus();
  }

  // Another repository: nothing is selected, the filter starts over.
  $effect(() => {
    void tab.id;
    untrack(() => {
      query = "";
      closedFolders = {};
    });
  });

  const folderOpen = (section: string, key: string) => filtering || !closedFolders[`${section}:${key}`];
  function toggleFolder(section: string, key: string) {
    const k = `${section}:${key}`;
    if (closedFolders[k]) delete closedFolders[k];
    else closedFolders[k] = true;
  }
</script>

{#snippet pills(ref: GitRef)}
  {#if ref.kind === "local" && (ref.ahead > 0 || ref.behind > 0)}
    <span class="pills" title="{ref.ahead} to push, {ref.behind} to pull" aria-label="{ref.ahead} to push, {ref.behind} to pull">
      {#if ref.behind > 0}<span class="pill down">↓{ref.behind}</span>{/if}
      {#if ref.ahead > 0}<span class="pill up">↑{ref.ahead}</span>{/if}
    </span>
  {/if}
{/snippet}

{#snippet tree(section: string, nodes: TreeNode[], level: number)}
  {#each nodes as node (node.key)}
    {@const ref = node.ref}
    {#if node.children.length > 0}
      <li class="folder" style:--level={level}>
        <button class="row folder-row" aria-expanded={folderOpen(section, node.key)} onclick={() => toggleFolder(section, node.key)}>
          <span class="chev" class:open={folderOpen(section, node.key)}><Icon name="chevron-right" size="sm" /></span>
          <Icon name="folder" size="sm" />
          <span class="main-text">{node.name}</span>
        </button>
        {#if ref}
          <ul>{@render leaf(section, node, ref, level + 1)}</ul>
        {/if}
        {#if folderOpen(section, node.key)}
          <ul>{@render tree(section, node.children, level + 1)}</ul>
        {/if}
      </li>
    {:else if ref}
      {@render leaf(section, node, ref, level)}
    {/if}
  {/each}
{/snippet}

{#snippet leaf(section: string, node: TreeNode, ref: GitRef, level: number)}
  {@const park = parkedBy.get(ref.name)}
  <li
    class="leaf"
    class:current={ref.current}
    class:selected={app.selection.ref === ref.full}
    style:--level={level}
    data-testid="sidebar-item"
    data-ref={ref.full}
    oncontextmenu={(e) => {
      e.preventDefault();
      openMenu(ref, { x: e.clientX, y: e.clientY });
    }}
  >
    <button
      class="row"
      aria-current={ref.current ? "true" : undefined}
      title={ref.name}
      onclick={() => select(ref)}
      ondblclick={() => ref.kind !== "tag" && !ref.current && switchBranch(host, ref.name)}
    >
      <Icon name={ref.kind === "tag" ? "tag" : "branch"} size="sm" />
      <span class="main-text">{node.name}</span>
      {#if ref.current}<span class="tag current-mark" aria-label="current branch"><Icon name="check" size="sm" /></span>{/if}
      {#if park}<span class="parked" title="{park.files.length} files parked on this branch" aria-label="{park.files.length} files parked">●{park.files.length}</span>{/if}
      {@render pills(ref)}
    </button>
    <button
      class="more"
      aria-label="Actions for {ref.name}"
      onclick={(e) => openMenu(ref, e.currentTarget as HTMLElement)}
    >
      <Icon name="more" size="sm" />
    </button>
  </li>
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<nav class="sidebar" aria-label="Repository" onkeydown={keydown}>
  <div class="filter">
    <Icon name="search" size="sm" />
    <input
      type="search"
      placeholder="Filter references"
      aria-label="Filter references"
      data-testid="sidebar-filter"
      bind:value={query}
      onkeydown={(e) => {
        if (e.key === "Escape" && query !== "") {
          e.stopPropagation();
          query = "";
        }
      }}
    />
  </div>

  <div class="scroll">
    <div class="places" role="group" aria-label="Places">
      <button class="row place" class:active={rowOpen("changes")} aria-pressed={rowOpen("changes")} data-testid="place-changes" onclick={openChanges}>
        <Icon name="commit" size="sm" />
        <span class="main-text">Working copy</span>
        {#if ws.changes > 0}<span class="count" data-testid="working-copy-count" aria-label="{ws.changes} changed files">{ws.changes}</span>{/if}
      </button>
      <button class="row place" class:active={rowOpen("graph")} aria-pressed={rowOpen("graph")} data-testid="place-history" onclick={openHistory}>
        <Icon name="graph" size="sm" />
        <span class="main-text">History</span>
      </button>
      <button class="row place" class:active={rowOpen("file")} aria-pressed={rowOpen("file")} data-testid="place-files" onclick={openFiles}>
        <Icon name="folder-open" size="sm" />
        <span class="main-text">Files</span>
      </button>
      {#if ws.radarConflicts > 0}
        <button class="row place warn" data-testid="place-radar" onclick={() => views.open({ kind: "extension", id: "radar/forecast", props: {} })}>
          <Icon name="warning" size="sm" />
          <span class="main-text">Radar</span>
          <span class="count warn" aria-label="{ws.radarConflicts} expected conflicts">{ws.radarConflicts}</span>
        </button>
      {/if}
    </div>

    {#if local.length > 0 && (!filtering || localTree.length > 0)}
      <SidebarSection title="Branches" count={countRefs(localTree)} bind:open={openSections.branches} forceOpen={filtering} testid="sidebar-branches">
        <ul>{@render tree("branches", localTree, 0)}</ul>
      </SidebarSection>
    {:else if local.length === 0}
      <SidebarSection title="Branches" bind:open={openSections.branches} testid="sidebar-branches">
        <EmptyState compact title="No branches yet" action={{ label: "New branch", run: () => openGitWizard(host, { kind: "create-branch", preset: {} }) }} />
      </SidebarSection>
    {/if}

    {#if !filtering || remoteTree.length > 0}
      <SidebarSection title="Remotes" count={countRefs(remoteTree)} bind:open={openSections.remotes} forceOpen={filtering} testid="sidebar-remotes">
        {#if ws.remotes.length === 0}
          <EmptyState compact title="No remote" action={{ label: "Add a remote", run: () => openGitWizard(host, { kind: "add-remote", preset: {} }) }} />
        {:else}
          <ul>
            {@render tree("remotes", remoteTree, 0)}
            {#each ws.remotes.filter((r) => !filtering && !remoteTree.some((n) => n.name === r.name)) as r (r.name)}
              <li class="meta" data-testid="sidebar-item" title={r.url}>
                <span class="row static folder-row"><Icon name="link" size="sm" /><span class="main-text">{r.name}</span><span class="url">{r.url}</span></span>
              </li>
            {/each}
          </ul>
        {/if}
      </SidebarSection>
    {/if}

    {#if tags.length > 0 && (!filtering || tagTree.length > 0)}
      <SidebarSection title="Tags" count={countRefs(tagTree)} bind:open={openSections.tags} forceOpen={filtering} testid="sidebar-tags">
        <ul>{@render tree("tags", tagTree, 0)}</ul>
      </SidebarSection>
    {/if}

    {#if parked.length > 0}
      <SidebarSection title="Parked" count={parked.length} bind:open={openSections.parked} forceOpen={filtering} testid="sidebar-parked">
        <ul>
          {#each parked as p (p.reference)}
            <li class="leaf" data-testid="sidebar-item" style:--level={0}>
              <button class="row" title="{p.files.length} files parked on {p.branch}" onclick={() => switchBranch(host, p.branch)}>
                <Icon name="stash" size="sm" />
                <span class="main-text">{p.branch}</span>
                <span class="tag">{p.files.length} {p.files.length === 1 ? "file" : "files"}{p.orphaned ? " · branch gone" : ""}</span>
              </button>
            </li>
          {/each}
        </ul>
      </SidebarSection>
    {/if}

    {#if stashes.length > 0}
      <SidebarSection title="Stashes" count={stashes.length} bind:open={openSections.stashes} forceOpen={filtering} testid="sidebar-stashes">
        <ul>
          {#each stashes as st (st.index)}
            <li class="leaf" data-testid="sidebar-item" style:--level={0}>
              <button class="row" title={st.message} onclick={() => app.select({})}>
                <Icon name="stash" size="sm" />
                <span class="main-text">{st.message}</span>
                {#if st.branch}<span class="tag">{st.branch}</span>{/if}
              </button>
            </li>
          {/each}
        </ul>
      </SidebarSection>
    {/if}

    {#if ws.hasHost && (!filtering || pulls.length > 0)}
      <SidebarSection title="Pull requests" count={pulls.length} bind:open={openSections.pulls} forceOpen={filtering} testid="sidebar-pulls">
        {#if pulls.length === 0}
          <EmptyState compact title="No open pull requests" />
        {:else}
          <ul>
            {#each pulls as p (p.number)}
              <li class="leaf" data-testid="sidebar-item" style:--level={0}>
                <button class="row" title={p.title} onclick={() => views.open({ kind: "review", number: p.number })}>
                  <Icon name="review" size="sm" />
                  <span class="main-text">{p.title}</span>
                  <span class="tag">#{p.number}{p.draft ? " · draft" : ""}</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </SidebarSection>
    {/if}

    <SubmodulesSection {app} {tab} />

    {#if worktrees.length > 1}
      <SidebarSection title="Worktrees" count={worktrees.length} bind:open={openSections.worktrees} forceOpen={filtering} testid="worktrees">
        <ul>
          {#each worktrees as w (w.path)}
            <li class="leaf" class:current={w.path === tab.id} data-testid="sidebar-item" style:--level={0}>
              <button
                class="row"
                disabled={w.missing}
                aria-current={w.path === tab.id ? "true" : undefined}
                title={w.missing ? `${w.path} is gone (git worktree prune removes the entry)` : w.path}
                onclick={() => app.open(w.path)}
              >
                <Icon name="folder" size="sm" />
                <span class="main-text">{name(w.path)}</span>
                <span class="tag">{[w.branch ?? `detached ${w.head.slice(0, 7)}`, w.locked ? "locked" : "", w.missing ? "missing" : ""].filter(Boolean).join(" · ")}</span>
              </button>
            </li>
          {/each}
        </ul>
      </SidebarSection>
    {/if}

    {#each app.region("sidebar") as section (section.id)}
      <SidebarSection title={section.title} testid="sidebar-extra-{section.id}">
        <section.component {app} />
      </SidebarSection>
    {/each}

    {#if filtering && countRefs(localTree) + countRefs(remoteTree) + countRefs(tagTree) + pulls.length + parked.length + stashes.length + worktrees.length === 0}
      <EmptyState title="Nothing matches “{query.trim()}”" text="Names of branches, tags, pull requests and worktrees are searched." action={{ label: "Clear the filter", run: () => (query = "") }} testid="sidebar-no-match" />
    {/if}
    {#if !current && local.length > 0 && !filtering}
      <p class="note">Not on a branch.</p>
    {/if}
  </div>
</nav>

{#if menu && menuOpen}
  <Menu items={entries} anchor={menu.anchor} bind:open={menuOpen} label="Actions for {menu.ref.name}" onclose={() => (menu = null)} />
{/if}

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    background: var(--rt-bg-panel);
    border-right: 1px solid var(--rt-border);
  }
  .filter {
    display: flex;
    align-items: center;
    gap: var(--rt-space-3);
    margin: var(--rt-space-4) var(--rt-space-4) var(--rt-space-3);
    padding: 0 var(--rt-space-4);
    height: var(--rt-control-md);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md);
    background: var(--rt-surface-1);
    color: var(--rt-fg-subtle);
  }
  .filter:focus-within {
    border-color: var(--rt-border-focus);
    box-shadow: var(--rt-focus-ring);
  }
  .filter input {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: none;
    font: var(--rt-font-small);
    color: var(--rt-fg);
  }
  .filter input::-webkit-search-cancel-button {
    display: none;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding-bottom: var(--rt-space-6);
  }
  .places {
    display: flex;
    flex-direction: column;
    padding: 0 var(--rt-space-3) var(--rt-space-3);
    margin-bottom: var(--rt-space-3);
    border-bottom: 1px solid var(--rt-border);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    position: relative;
    min-width: 0;
  }
  .leaf {
    display: flex;
    align-items: center;
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--rt-space-3);
    flex: 1;
    min-width: 0;
    height: var(--rt-row-h);
    padding: 0 var(--rt-space-3) 0 calc(var(--rt-space-4) + var(--level, 0) * 14px);
    border: none;
    border-radius: var(--rt-radius-md);
    background: none;
    color: var(--rt-fg);
    font: var(--rt-font-body);
    text-align: left;
    cursor: default;
  }
  .place {
    padding-left: var(--rt-space-4);
    width: 100%;
  }
  .row :global(svg) {
    flex: none;
    color: var(--rt-fg-subtle);
  }
  .row:hover:not(:disabled),
  .leaf:hover .row {
    background: var(--rt-bg-hover);
  }
  .row.active,
  .selected .row {
    background: var(--rt-bg-selected);
  }
  .row.active :global(svg),
  .selected .row :global(svg) {
    color: var(--rt-accent);
  }
  .row:disabled {
    color: var(--rt-fg-muted);
  }
  .row.static {
    cursor: default;
  }
  .leaf .row {
    padding-left: calc(var(--rt-space-4) + 18px + var(--level, 0) * 14px);
  }
  .current .row {
    font-weight: var(--rt-weight-semibold);
  }
  .current-mark :global(svg) {
    color: var(--rt-ok);
  }
  .folder-row {
    color: var(--rt-fg-muted);
  }
  .chev {
    display: inline-flex;
    transition: transform var(--rt-motion-fast) var(--rt-ease);
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .main-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .row > .main-text {
    flex: 0 1 auto;
  }
  .tag,
  .url {
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    margin-left: auto;
    min-width: 0;
  }
  .current-mark {
    margin-left: 0;
  }
  .url {
    flex: 1;
    text-align: right;
    font-family: var(--rt-font-mono);
    font-size: var(--rt-text-caption);
  }
  .pills {
    display: inline-flex;
    gap: var(--rt-space-2);
    margin-left: auto;
    flex: none;
  }
  .pill {
    font: var(--rt-font-caption);
    font-variant-numeric: tabular-nums;
    padding: 0 var(--rt-space-3);
    border-radius: var(--rt-radius-pill);
    background: var(--rt-surface-sunken);
    color: var(--rt-fg-muted);
  }
  .pill.down {
    color: var(--rt-info-fg);
    background: var(--rt-info-bg);
  }
  .pill.up {
    color: var(--rt-ok-fg);
    background: var(--rt-ok-bg);
  }
  .parked {
    font: var(--rt-font-caption);
    color: var(--rt-warn-fg);
    background: var(--rt-warn-bg);
    border-radius: var(--rt-radius-pill);
    padding: 0 var(--rt-space-3);
    flex: none;
    margin-left: auto;
  }
  .count {
    margin-left: auto;
    min-width: 18px;
    padding: 0 var(--rt-space-3);
    text-align: center;
    border-radius: var(--rt-radius-pill);
    background: var(--rt-accent-subtle);
    color: var(--rt-accent-subtle-fg);
    font: var(--rt-font-caption);
    font-variant-numeric: tabular-nums;
  }
  .count.warn,
  .place.warn .main-text {
    background: var(--rt-warn-bg);
    color: var(--rt-warn-fg);
  }
  .place.warn .main-text {
    background: none;
  }
  .more {
    position: absolute;
    right: var(--rt-space-2);
    top: 50%;
    transform: translateY(-50%);
    display: none;
    place-items: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: none;
    border-radius: var(--rt-radius-sm);
    background: var(--rt-bg-hover);
    color: var(--rt-fg-muted);
  }
  .leaf:hover .more,
  .leaf:focus-within .more {
    display: grid;
  }
  .more:hover {
    color: var(--rt-fg);
  }
  .meta .row {
    color: var(--rt-fg-muted);
  }
  .note {
    margin: var(--rt-space-4) var(--rt-space-5);
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
  }
</style>

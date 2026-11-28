<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 8, strand A: the context bar, the same in every view: back and forward, the branch you
     are on (⌘B), whatever the sync strand registers next to it (left), and on the right what
     strands and add-ons register (the sparkle of the AI strand, for one), the terminal when it
     is switched on, and the inspector. A region with no entries renders nothing. -->
<script lang="ts">
  import { ExtensionGitActions, getGitHost } from "@tailor-kit/git-ui";
  import { Icon, IconButton } from "@tailor-kit/ui";
  import { onMount } from "svelte";

  import type { AppState } from "../state/app.svelte";
  import { terminalSettings, terminalStore } from "../terminal/terminal-state.svelte";
  import { openBranchSwitcher, switchBranch } from "./branch-actions";
  import type { NavController } from "./nav-controller.svelte";
  import type { WorkspaceState } from "./workspace.svelte";

  let { app, ws, nav }: { app: AppState; ws: WorkspaceState; nav: NavController } = $props();

  const host = getGitHost();
  // svelte-ignore state_referenced_locally
  const terminal = terminalStore(app);

  // The history is plain TypeScript: re-read the two flags when it says something changed.
  let version = $state(0);
  onMount(() => app.nav.subscribe(() => version++));
  const canBack = $derived((void version, app.nav.canBack));
  const canForward = $derived((void version, app.nav.canForward));

  const summary = $derived(app.activeTab ? ws.summaries[app.activeTab.id] : undefined);
  const branch = $derived(ws.refs.find((r) => r.kind === "local" && r.current)?.name ?? summary?.branch ?? null);
  const left = $derived(app.region("toolbar").filter((i) => i.placement === "left"));
  const right = $derived(app.region("toolbar").filter((i) => i.placement === "right"));

  function pickBranch() {
    if (!openBranchSwitcher(app)) void switchBranch(host, "");
  }
</script>

<div class="context" role="toolbar" aria-label="Repository context" data-testid="context-bar">
  <div class="group">
    <IconButton icon="chevron-left" label="Back" shortcut="Mod+[" size="sm" disabled={!canBack} data-testid="nav-back" onclick={() => nav.back()} />
    <IconButton icon="chevron-right" label="Forward" shortcut="Mod+]" size="sm" disabled={!canForward} data-testid="nav-forward" onclick={() => nav.forward()} />
  </div>

  <button class="branch" data-testid="branch-button" aria-label={branch ? `Branch ${branch}, switch branch` : "Not on a branch, switch branch"} title="Switch branch (⌘B / Ctrl+B)" onclick={pickBranch}>
    <Icon name="branch" size="sm" />
    <span class="name">{branch ?? "No branch"}</span>
    <Icon name="chevron-down" size="sm" />
  </button>

  {#each left as item (item.id)}
    <span class="slot" data-toolbar={item.id}><item.component {app} /></span>
  {/each}

  <span class="spacer"></span>

  {#if app.activeTab}
    <!-- What extensions offer on the repository (the former panel menu and its inline actions);
         nothing is rendered when there are none. -->
    <div class="repo-actions" data-testid="git-repository-actions">
      <ExtensionGitActions target={{ kind: "repository", repository: app.activeTab.id }} label="Repository actions" variant="ghost" />
    </div>
  {/if}
  {#each right as item (item.id)}
    <span class="slot" data-toolbar={item.id}><item.component {app} /></span>
  {/each}
  {#if terminalSettings.enabled}
    <IconButton icon="code" label="Terminal" shortcut="Ctrl+`" size="sm" pressed={terminal.open} data-testid="toolbar-terminal" onclick={() => void terminal.toggle()} />
  {/if}
  <IconButton
    icon="info"
    label="Inspector"
    shortcut="Mod+I"
    size="sm"
    pressed={app.layout.inspectorOpen}
    data-testid="inspector-toggle"
    aria-expanded={app.layout.inspectorOpen}
    onclick={() => app.layout.toggleInspector()}
  />
</div>

<style>
  .context {
    display: flex;
    align-items: center;
    gap: var(--rt-space-4);
    height: 40px;
    padding: 0 var(--rt-space-5);
    border-bottom: 1px solid var(--rt-border);
    background: var(--rt-surface-1);
    flex: none;
  }
  .group {
    display: flex;
    gap: var(--rt-space-1);
  }
  .branch {
    display: inline-flex;
    align-items: center;
    gap: var(--rt-space-3);
    height: var(--rt-control-md);
    max-width: 280px;
    padding: 0 var(--rt-space-4);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md);
    background: var(--rt-surface-2);
    color: var(--rt-fg);
    font: var(--rt-font-body);
    font-weight: var(--rt-weight-medium);
    cursor: pointer;
  }
  .branch:hover {
    background: var(--rt-bg-hover);
    border-color: var(--rt-border-strong);
  }
  .branch :global(svg) {
    color: var(--rt-fg-muted);
    flex: none;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .slot {
    display: inline-flex;
    align-items: center;
  }
  .repo-actions {
    display: inline-flex;
    align-items: center;
  }
  .spacer {
    flex: 1;
  }
</style>

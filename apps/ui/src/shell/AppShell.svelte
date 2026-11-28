<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<script lang="ts">
  import { GitViewHost, GitViews, provideGitViews, setGitHost } from "@tailor-kit/git-ui";
  import { DialogHost } from "@tailor-kit/shell";
  import { Icon } from "@tailor-kit/ui";
  import { onMount, untrack } from "svelte";

  import MergeFilesView from "../extensions/MergeFilesView.svelte";
  import type { AppState } from "../state/app.svelte";
  import { dispatchShortcut } from "../shortcuts";
  import { createGitHost } from "../state/git-host";
  import SettingsView from "../settings/SettingsView.svelte";
  import CloneDialog from "./CloneDialog.svelte";
  import QuickSwitcher from "./QuickSwitcher.svelte";
  import { visibleTabs } from "../groups/model";
  import RepoTabs from "./RepoTabs.svelte";
  import Sidebar from "./Sidebar.svelte";
  import StatusBar from "./StatusBar.svelte";
  import TerminalDock from "../terminal/TerminalDock.svelte";
  import { SUMMARY_REFRESH_MS, WorkspaceState } from "./workspace.svelte";

  let { app }: { app: AppState } = $props();

  // The Git views talk to the host, not to `AppState` (seam N6); the app is fixed for the shell.
  // svelte-ignore state_referenced_locally
  const views = provideGitViews(new GitViews());
  // svelte-ignore state_referenced_locally
  setGitHost(createGitHost(app, views));

  // svelte-ignore state_referenced_locally
  const ws = new WorkspaceState(app);
  const openClone = () => void app.showDialog({ title: "Clone repository", width: 520, component: CloneDialog, props: { ws } });

  // Summaries and the sidebar lists follow the tabs and what the views changed; summaries also age.
  $effect(() => {
    void app.set.tabs.map((t) => t.id).join("\n");
    void app.reloadCount;
    untrack(() => void ws.refreshSummaries());
  });
  $effect(() => {
    void app.set.active;
    void app.reloadCount;
    untrack(() => void ws.refreshSidebar());
  });
  onMount(() => {
    if (location.hash.startsWith("#settings")) ws.openSettings();
    const timer = setInterval(() => void ws.refreshSummaries(), SUMMARY_REFRESH_MS);
    return () => clearInterval(timer);
  });

  // Another repository shows its own views: the open one belongs to the tab it was opened in.
  $effect(() => {
    void app.set.active;
    untrack(() => views.close());
  });

  const dialog = $derived(app.dialog ? { seq: app.dialog.seq, title: app.dialog.dialog.title, width: app.dialog.dialog.width, open: app.dialog.dialog } : null);

  // Add-on panels (wave 5): the bar and its button exist only when an add-on brought a panel.
  // svelte-ignore state_referenced_locally
  const panels = app.addons.panels ?? [];
  let panelOpen = $state(false);
  let panelId = $state<string | null>(null);
  const panel = $derived(panels.find((p) => p.id === panelId) ?? panels[0]);
  const togglePanel = () => (panelOpen = !panelOpen);

  const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);

  // Shortcuts of the shell: ⌘O / Ctrl+O opens, ⌘P / Ctrl+P switches repository, ⌘, / Ctrl+,
  // opens the settings, ⌘1…9 / Ctrl+1…9 picks a tab, Ctrl+Tab and Ctrl+Shift+Tab cycle.
  function keydown(e: KeyboardEvent) {
    // Keys of the `SHORTCUTS` table that other parts registered (⌘K, ⌘B, …), through `regions.ts`.
    if (dispatchShortcut(app, e)) return;
    const mod = mac ? e.metaKey : e.ctrlKey;
    if (panels.length > 0 && mod && e.shiftKey && !e.altKey && e.key.toLowerCase() === "a") {
      e.preventDefault();
      togglePanel();
    } else if (mod && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "o") {
      e.preventDefault();
      void app.pick();
    } else if (mod && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "p") {
      e.preventDefault();
      void ws.openSwitcher();
    } else if (mod && !e.shiftKey && !e.altKey && e.key === ",") {
      e.preventDefault();
      ws.openSettings();
    } else if (mod && /^[1-9]$/.test(e.key)) {
      const tab = visibleTabs(app.set)[Number(e.key) - 1];
      if (tab) {
        e.preventDefault();
        void app.activate(tab.id);
      }
    } else if (e.ctrlKey && e.key === "Tab") {
      e.preventDefault();
      void app.cycle(e.shiftKey ? -1 : 1);
    }
  }
</script>

<svelte:window onkeydown={keydown} />

<div class="shell">
  <RepoTabs {app} {ws} onclone={openClone} />
  {#if ws.settingsOpen}
    <SettingsView
      backend={app.backend}
      extra={app.addons.settingsPages ?? []}
      page={app.settingsPage}
      onclose={() => {
        ws.closeSettings();
        history.replaceState(null, "", location.pathname + location.search);
      }}
    />
  {:else if app.activeTab}
    <div class="body" class:with-bar={panels.length > 0}>
      <Sidebar {app} {ws} tab={app.activeTab} />
      <main data-testid="repository-view" aria-label={app.activeTab.name} class:viewing={views.current !== null}>
        {#if views.current}
          <GitViewHost {views} titles={{ merge: "Resolve conflicts" }} icons={{ merge: "merge" }}>
            <!-- The views the kit leaves to the product: "merge" lists the conflicted files (strand F). -->
            {#snippet hostView(view)}
              {#if view.kind === "merge"}<MergeFilesView {app} />{/if}
            {/snippet}
          </GitViewHost>
        {:else}
          <h1>{app.activeTab.name}</h1>
          <p class="muted">Choose Graph, all changes or Browse files in the sidebar.</p>
        {/if}
      </main>
      {#if panels.length > 0}
        <aside class="bar" class:open={panelOpen} aria-label="Panels">
          {#if panelOpen && panel}
            <div class="panel" data-testid="assistant-panel">
              <div class="tabs" role="tablist">
                {#each panels as p (p.id)}
                  <button
                    role="tab"
                    aria-selected={p.id === panel.id}
                    class:current={p.id === panel.id}
                    data-testid="assistant-tab-{p.id}"
                    onclick={() => (panelId = p.id)}
                  >
                    <Icon name={p.icon} size="sm" /> {p.title}
                  </button>
                {/each}
              </div>
              {#key panel.id}
                <div class="content"><panel.component {app} /></div>
              {/key}
            </div>
          {/if}
          <button
            class="toggle"
            data-testid="assistant-toggle"
            aria-expanded={panelOpen}
            aria-label={panelOpen ? "Hide panels" : "Show panels"}
            title="{panelOpen ? 'Hide' : 'Show'} panels ({mac ? '⌘⇧A' : 'Ctrl+Shift+A'})"
            onclick={togglePanel}
          >
            <Icon name={panel?.icon ?? "spark"} />
          </button>
        </aside>
      {/if}
    </div>
  {:else if app.ready}
    <main class="empty" data-testid="empty-state">
      <h1>No repository open</h1>
      <p class="muted">Open a folder inside a Git working tree.</p>
      <button class="primary" onclick={app.pick}>Open repository</button>
      <div class="more">
        <button onclick={openClone}>Clone repository…</button>
        <button onclick={ws.init}>Create repository…</button>
      </div>
      <p class="muted hint">{mac ? "⌘O" : "Ctrl+O"}</p>
    </main>
  {:else}
    <main class="empty" aria-busy="true"></main>
  {/if}
  <!-- Wave 7, strand A: the built-in terminal; renders nothing while it is off. -->
  <TerminalDock {app} hidden={ws.settingsOpen} />
  <StatusBar {app} />
</div>

<QuickSwitcher {app} {ws} onclone={openClone} oninit={ws.init} />

<DialogHost {dialog} onclose={() => app.closeDialog()}>
  {#snippet content(open)}
    <open.open.component close={(result?: unknown) => app.closeDialog(result)} props={open.open.props ?? {}} />
  {/snippet}
</DialogHost>

<style>
  .shell {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    grid-auto-rows: auto;
    height: 100%;
  }
  .body {
    display: grid;
    grid-template-columns: 320px 1fr;
    min-height: 0;
  }
  .body.with-bar {
    grid-template-columns: 320px 1fr auto;
  }
  .bar {
    display: flex;
    flex-direction: row-reverse;
    align-items: flex-start;
    min-height: 0;
    border-left: 1px solid var(--rt-border);
  }
  .toggle {
    margin: var(--rt-space-2);
  }
  .panel {
    display: flex;
    flex-direction: column;
    width: 340px;
    height: 100%;
    min-height: 0;
    border-right: 1px solid var(--rt-border);
  }
  .tabs {
    display: flex;
    gap: var(--rt-space-2);
    padding: var(--rt-space-2);
    border-bottom: 1px solid var(--rt-border);
  }
  .tabs .current {
    font-weight: 600;
  }
  .content {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
  main {
    padding: var(--rt-space-6);
    overflow: auto;
  }
  main.viewing {
    display: flex;
    flex-direction: column;
    padding: 0;
    min-height: 0;
  }
  h1 {
    margin: 0 0 var(--rt-space-4);
    font-size: 16px;
  }
  .muted {
    color: var(--rt-fg-muted);
    margin: 0 0 var(--rt-space-5);
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
  }
  .primary {
    background: var(--rt-accent-solid);
    color: var(--rt-accent-solid-fg);
    border: none;
    border-radius: var(--rt-radius-md);
    padding: var(--rt-space-4) var(--rt-space-6);
    font-weight: 600;
  }
  .more {
    display: flex;
    gap: var(--rt-space-4);
    margin-top: var(--rt-space-4);
  }
  .hint {
    margin-top: var(--rt-space-4);
    font-size: var(--rt-text-small);
  }
</style>

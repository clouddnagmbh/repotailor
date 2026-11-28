<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 8, strand A: the window. Five zones (docs/wellen/welle-8.md, 3.1): tabs, the context bar,
     the sidebar (references only), the main area (one view, never empty) and the inspector,
     above the status bar. The shell only draws what is registered in `regions.ts`; keys resolve
     to the entries registered for them (`dispatchShortcut`). -->
<script lang="ts">
  import { GitPanel, GitViewHost, provideGitViews, setGitHost } from "@tailor-kit/git-ui";
  import { DialogHost, Resizer } from "@tailor-kit/shell";
  import { onDestroy, onMount, untrack } from "svelte";

  import { REVEAL_EVENT } from "../ai/controller.svelte";
  import MergeFilesView from "../extensions/MergeFilesView.svelte";
  import { visibleTabs } from "../groups/model";
  import type { AppState } from "../state/app.svelte";
  import { dispatchShortcut } from "../shortcuts";
  import { createGitHost } from "../state/git-host";
  import SettingsView from "../settings/SettingsView.svelte";
  import { appearance } from "./appearance.svelte";
  import CloneDialog from "./CloneDialog.svelte";
  import ContextBar from "./ContextBar.svelte";
  import DefaultMain from "./DefaultMain.svelte";
  import FirstRun from "./FirstRun.svelte";
  import Inspector from "./Inspector.svelte";
  import { NavController, ShellViews } from "./nav-controller.svelte";
  import QuickSwitcher from "./QuickSwitcher.svelte";
  import { registerShell } from "./register";
  import RepoTabs from "./RepoTabs.svelte";
  import Sidebar from "./Sidebar.svelte";
  import StatusBar from "./StatusBar.svelte";
  import TerminalAsk from "./TerminalAsk.svelte";
  import TerminalDock from "../terminal/TerminalDock.svelte";
  import { openConflictsIfAny } from "../workspace/conflict-auto";
  import { SUMMARY_REFRESH_MS, WorkspaceState } from "./workspace.svelte";

  let { app }: { app: AppState } = $props();

  appearance();

  // The Git views talk to the host, not to `AppState` (seam N6); the app is fixed for the shell.
  // svelte-ignore state_referenced_locally
  const views = provideGitViews(new ShellViews()) as ShellViews;
  // svelte-ignore state_referenced_locally
  setGitHost(createGitHost(app, views));

  // svelte-ignore state_referenced_locally
  const ws = new WorkspaceState(app);
  // svelte-ignore state_referenced_locally
  const nav = new NavController(app, views);
  nav.bind();
  // svelte-ignore state_referenced_locally
  const openClone = (url?: string) =>
    void app.showDialog({ title: "Clone repository", width: 520, component: CloneDialog, props: { ws, ...(url ? { url } : {}) } });

  // svelte-ignore state_referenced_locally
  const addonIds = [...(app.addons.panels ?? []).map((p) => p.id), ...(app.addons.inspectorTabs ?? []).map((t) => t.id)];
  // svelte-ignore state_referenced_locally
  const unregister = registerShell(app, {
    nav,
    ws,
    clone: openClone,
    addonTab: () => addonIds.find((id) => app.region("inspector").some((t) => t.id === id)) ?? null,
  });
  onDestroy(unregister);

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
    // A part that wants its inspector tab seen (the AI's "Explain") asks with REVEAL_EVENT; the
    // shell opens the inspector on that tab when it holds one, else the asker shows a dialog.
    const reveal = (e: Event) => {
      const tab = (e as CustomEvent<{ tab?: string }>).detail?.tab;
      if (!tab || !app.region("inspector").some((t) => t.id === tab)) return;
      e.preventDefault();
      app.layout.showInspector(tab);
    };
    window.addEventListener(REVEAL_EVENT, reveal);
    return () => {
      clearInterval(timer);
      window.removeEventListener(REVEAL_EVENT, reveal);
    };
  });

  // Wave 8, strand C: a pull, merge or rebase that stopped with conflicts opens the conflict view by itself.
  $effect(() => {
    void app.reloadCount;
    void app.activeTab?.id;
    untrack(() => void openConflictsIfAny(app, views));
  });

  // Another repository shows its own views and its own selection: the open one belongs to the tab
  // it was opened in. (`reset`, not `close`: leaving a repository is not "back".)
  $effect(() => {
    void app.set.active;
    untrack(() => {
      views.reset();
      app.select({});
    });
  });

  const dialog = $derived(app.dialog ? { seq: app.dialog.seq, title: app.dialog.dialog.title, width: app.dialog.dialog.width, open: app.dialog.dialog } : null);

  const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);

  // Shortcuts: the entries registered for an id of `SHORTCUTS` (back, forward, sidebar, inspector,
  // repositories, settings, and what other strands register), then ⌘1…9 / Ctrl+1…9 for a tab and
  // Ctrl+Tab / Ctrl+Shift+Tab to cycle.
  function keydown(e: KeyboardEvent) {
    if (e.defaultPrevented) return;
    if (dispatchShortcut(app, e, mac)) return;
    const mod = mac ? e.metaKey : e.ctrlKey;
    if (mod && !e.shiftKey && !e.altKey && /^[1-9]$/.test(e.key)) {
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

  // The mouse buttons "back" and "forward" (4 and 5).
  function mouseup(e: MouseEvent) {
    if (e.button !== 3 && e.button !== 4) return;
    e.preventDefault();
    void (e.button === 3 ? nav.back() : nav.forward());
  }

  const inspectorVisible = $derived(app.activeTab !== null && app.layout.inspectorOpen);
  // The classic panel (commit form, sync, tools) stays beside the main area until the strands that
  // replace it (changes workspace, sync cluster) have registered their own.
  const classicPanel = $derived(!app.regions.has("main"));
</script>

<svelte:window onkeydown={keydown} onmouseup={mouseup} onauxclick={(e) => (e.button === 3 || e.button === 4) && e.preventDefault()} />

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
    <div class="work">
      <ContextBar {app} {ws} {nav} />
      <div class="body">
        {#if app.layout.sidebarOpen}
          <div class="side" style:width="{app.layout.sidebarWidth}px">
            <Sidebar {app} {ws} tab={app.activeTab} />
          </div>
          <Resizer label="Resize the sidebar" orientation="vertical" value={app.layout.sidebarWidth} min={180} max={420} onresize={app.layout.setSidebarWidth} testid="sidebar-resizer" />
        {/if}
        {#if classicPanel}
          <aside class="classic" aria-label="Commit and sync">
            {#key app.activeTab.id}
              <GitPanel onopen={(info) => app.open(info.location)} />
            {/key}
          </aside>
        {/if}
        <main data-testid="repository-view" aria-label={app.activeTab.name} class:viewing={views.current !== null}>
          {#if views.current}
            <GitViewHost {views} titles={{ merge: "Resolve conflicts" }} icons={{ merge: "merge" }}>
              <!-- The views the kit leaves to the product: "merge" lists the conflicted files (strand F). -->
              {#snippet hostView(view)}
                {#if view.kind === "merge"}<MergeFilesView {app} />{/if}
              {/snippet}
            </GitViewHost>
          {:else}
            <DefaultMain {app} {ws} />
          {/if}
        </main>
        {#if inspectorVisible}
          <!-- The handle sits left of the panel: dragging it left widens the panel, so the size is negated. -->
          <Resizer
            label="Resize the inspector"
            orientation="vertical"
            value={-app.layout.inspectorWidth}
            min={-560}
            max={-280}
            onresize={(v) => app.layout.setInspectorWidth(-v)}
            testid="inspector-resizer"
          />
          <div class="insp" style:width="{app.layout.inspectorWidth}px">
            <Inspector {app} {ws} />
          </div>
        {/if}
      </div>
    </div>
  {:else if app.ready}
    <FirstRun {app} {ws} onclone={openClone} />
  {:else}
    <main class="empty" aria-busy="true"></main>
  {/if}
  <!-- Wave 7, strand A: the built-in terminal; renders nothing while it is off. -->
  <TerminalDock {app} hidden={ws.settingsOpen} />
  <TerminalAsk {app} />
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
    min-width: 0;
  }
  .work {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    min-height: 0;
    min-width: 0;
  }
  .body {
    display: flex;
    min-height: 0;
    min-width: 0;
  }
  .side,
  .insp {
    flex: none;
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
  }
  .side > :global(*),
  .insp > :global(*) {
    flex: 1;
  }
  .classic {
    flex: none;
    width: 340px;
    overflow-y: auto;
    border-right: 1px solid var(--rt-border);
    background: var(--rt-bg-panel);
  }
  main {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--rt-bg);
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
  }
</style>

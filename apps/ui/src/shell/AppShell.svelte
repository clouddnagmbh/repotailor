<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<script lang="ts">
  import { GitViewHost, GitViews, provideGitViews, setGitHost } from "@tailor-kit/git-ui";
  import { DialogHost } from "@tailor-kit/shell";
  import { untrack } from "svelte";

  import type { AppState } from "../state/app.svelte";
  import { createGitHost } from "../state/git-host";
  import RepoTabs from "./RepoTabs.svelte";
  import Sidebar from "./Sidebar.svelte";
  import StatusBar from "./StatusBar.svelte";

  let { app }: { app: AppState } = $props();

  // The Git views talk to the host, not to `AppState` (seam N6); the app is fixed for the shell.
  // svelte-ignore state_referenced_locally
  const views = provideGitViews(new GitViews());
  // svelte-ignore state_referenced_locally
  setGitHost(createGitHost(app, views));

  // Another repository shows its own views: the open one belongs to the tab it was opened in.
  $effect(() => {
    void app.set.active;
    untrack(() => views.close());
  });

  const dialog = $derived(app.dialog ? { seq: app.dialog.seq, title: app.dialog.dialog.title, width: app.dialog.dialog.width, open: app.dialog.dialog } : null);

  const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);

  // Shortcuts of the shell: ⌘O / Ctrl+O opens, ⌘1…9 / Ctrl+1…9 picks a tab, Ctrl+Tab and
  // Ctrl+Shift+Tab cycle. The command palette (⌘P) comes after wave 0.
  function keydown(e: KeyboardEvent) {
    const mod = mac ? e.metaKey : e.ctrlKey;
    if (mod && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "o") {
      e.preventDefault();
      void app.pick();
    } else if (mod && /^[1-9]$/.test(e.key)) {
      const tab = app.set.tabs[Number(e.key) - 1];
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
  <RepoTabs {app} />
  {#if app.activeTab}
    <div class="body">
      <Sidebar {app} tab={app.activeTab} />
      <main data-testid="repository-view" aria-label={app.activeTab.name} class:viewing={views.current !== null}>
        {#if views.current}
          <GitViewHost {views} />
        {:else}
          <h1>{app.activeTab.name}</h1>
          <p class="muted">Choose Graph, all changes or Browse files in the sidebar.</p>
        {/if}
      </main>
    </div>
  {:else if app.ready}
    <main class="empty" data-testid="empty-state">
      <h1>No repository open</h1>
      <p class="muted">Open a folder inside a Git working tree.</p>
      <button class="primary" onclick={app.pick}>Open repository</button>
      <p class="muted hint">{mac ? "⌘O" : "Ctrl+O"}</p>
    </main>
  {:else}
    <main class="empty" aria-busy="true"></main>
  {/if}
  <StatusBar {app} />
</div>

<DialogHost {dialog} onclose={() => app.closeDialog()}>
  {#snippet content(open)}
    <open.open.component close={(result?: unknown) => app.closeDialog(result)} props={open.open.props ?? {}} />
  {/snippet}
</DialogHost>

<style>
  .shell {
    display: grid;
    grid-template-rows: auto 1fr auto;
    height: 100%;
  }
  .body {
    display: grid;
    grid-template-columns: 320px 1fr;
    min-height: 0;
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
  .hint {
    margin-top: var(--rt-space-4);
    font-size: var(--rt-text-small);
  }
</style>

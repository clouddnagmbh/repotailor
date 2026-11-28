<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The settings view: a list of the pages of `pages.ts` and the chosen page. The page is in the
     URL hash (`#settings/<id>`). Without any page it says so instead of showing nothing. -->
<script lang="ts">
  import type { Backend } from "../commands/backend";
  import { settingsPages, type SettingsPage } from "./pages";

  let {
    backend,
    onclose,
    extra = [],
    page = null,
  }: { backend: Backend; onclose: () => void; extra?: SettingsPage[]; page?: string | null } = $props();

  // svelte-ignore state_referenced_locally
  const pages = [...settingsPages(), ...extra];
  const fromHash = () => (typeof location === "undefined" ? "" : location.hash.replace(/^#settings\/?/, ""));
  // svelte-ignore state_referenced_locally
  let chosen = $state(page ?? fromHash());
  const current = $derived(pages.find((p) => p.id === chosen) ?? pages[0]);

  function choose(id: string) {
    chosen = id;
    if (typeof history !== "undefined") history.replaceState(null, "", `#settings/${id}`);
  }
  $effect(() => {
    if (page) choose(page);
  });
  $effect(() => {
    if (current && typeof history !== "undefined" && fromHash() !== current.id) {
      history.replaceState(null, "", `#settings/${current.id}`);
    }
  });
</script>

<section class="settings" data-testid="settings" aria-label="Settings">
  <header>
    <h1>Settings</h1>
    <button class="close" onclick={onclose}>Done</button>
  </header>
  {#if current}
    <div class="layout">
      <nav aria-label="Settings pages">
        {#each pages as page (page.id)}
          <button class:active={page.id === current.id} aria-current={page.id === current.id ? "page" : undefined} onclick={() => choose(page.id)}>
            {page.title}
          </button>
        {/each}
      </nav>
      <div class="page" data-testid="settings-page-{current.id}">
        {#key current.id}
          <current.component {backend} />
        {/key}
      </div>
    </div>
  {:else}
    <p class="empty" data-testid="settings-empty">There is nothing to set up yet.</p>
  {/if}
</section>

<style>
  .settings {
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: var(--rt-space-6);
    gap: var(--rt-space-5);
    overflow: auto;
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  h1 {
    font-size: 16px;
    margin: 0;
  }
  .layout {
    display: grid;
    grid-template-columns: 200px 1fr;
    gap: var(--rt-space-6);
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  nav button {
    text-align: left;
    border: none;
    background: none;
    padding: var(--rt-space-3) var(--rt-space-4);
    border-radius: var(--rt-radius-md);
    color: var(--rt-fg);
  }
  nav button:hover {
    background: var(--rt-bg-hover);
  }
  nav button.active {
    background: var(--rt-bg-hover);
    font-weight: 600;
  }
  .empty {
    color: var(--rt-fg-muted);
  }
</style>

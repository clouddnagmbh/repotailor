<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 8, strand A: the inspector on the right (⌘I). It follows the selection and hosts the
     tabs registered in the `inspector` region (the AI strand's "Explain", the panels of add-ons)
     after its own "Details". Shown only while something is selected or the user opened it. -->
<script lang="ts">
  import { Icon, IconButton } from "@tailor-kit/ui";

  import type { AppState } from "../state/app.svelte";
  import InspectorDetails from "./InspectorDetails.svelte";
  import type { WorkspaceState } from "./workspace.svelte";

  let { app, ws }: { app: AppState; ws: WorkspaceState } = $props();

  const extra = $derived(app.region("inspector"));
  const tabs = $derived([{ id: "details", title: "Details", icon: "info" }, ...extra]);
  const current = $derived(tabs.find((t) => t.id === app.layout.inspectorTab) ?? tabs[0]!);
  const body = $derived(extra.find((t) => t.id === current.id));

  function keydown(e: KeyboardEvent) {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
    const i = tabs.findIndex((t) => t.id === current.id);
    const next = tabs[(i + (e.key === "ArrowRight" ? 1 : tabs.length - 1)) % tabs.length]!;
    app.layout.inspectorTab = next.id;
    e.preventDefault();
    queueMicrotask(() => document.getElementById(`inspector-tab-${next.id}`)?.focus());
  }
</script>

<aside class="inspector" aria-label="Inspector" data-testid="inspector">
  <div class="bar">
    <div class="tabs" role="tablist" aria-label="Inspector tabs" tabindex="-1" onkeydown={keydown}>
      {#each tabs as t (t.id)}
        <button
          role="tab"
          id="inspector-tab-{t.id}"
          aria-selected={t.id === current.id}
          aria-controls="inspector-panel"
          tabindex={t.id === current.id ? 0 : -1}
          class:current={t.id === current.id}
          data-testid="inspector-tab-{t.id}"
          onclick={() => (app.layout.inspectorTab = t.id)}
        >
          <Icon name={t.icon} size="sm" />
          <span>{t.title}</span>
        </button>
      {/each}
    </div>
    <IconButton icon="close" label="Close inspector" shortcut="Mod+I" size="sm" onclick={() => app.layout.toggleInspector()} />
  </div>
  <div class="panel" id="inspector-panel" role="tabpanel" aria-labelledby="inspector-tab-{current.id}" data-testid={body ? "assistant-panel" : "inspector-panel"}>
    {#key current.id}
      {#if body}
        <body.component {app} />
      {:else}
        <InspectorDetails {app} {ws} />
      {/if}
    {/key}
  </div>
</aside>

<style>
  .inspector {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    background: var(--rt-surface-1);
    border-left: 1px solid var(--rt-border);
  }
  .bar {
    display: flex;
    align-items: center;
    gap: var(--rt-space-3);
    height: var(--rt-bar-height);
    padding: 0 var(--rt-space-3) 0 var(--rt-space-4);
    border-bottom: 1px solid var(--rt-border);
    flex: none;
  }
  .tabs {
    display: flex;
    gap: var(--rt-space-1);
    flex: 1;
    min-width: 0;
    overflow-x: auto;
  }
  .tabs button {
    display: inline-flex;
    align-items: center;
    gap: var(--rt-space-3);
    height: var(--rt-control-sm);
    padding: 0 var(--rt-space-4);
    border: none;
    border-radius: var(--rt-radius-md);
    background: none;
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
    font-weight: var(--rt-weight-medium);
    white-space: nowrap;
    cursor: pointer;
  }
  .tabs button:hover {
    background: var(--rt-bg-hover);
    color: var(--rt-fg);
  }
  .tabs button.current {
    background: var(--rt-bg-selected);
    color: var(--rt-fg);
  }
  .panel {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
</style>

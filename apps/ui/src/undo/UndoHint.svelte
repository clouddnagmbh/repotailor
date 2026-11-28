<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 2, strand B: the "Undo" hint in the status bar for a few seconds after each operation,
     and the reason when an undo is refused (the shortcuts are installed by the extension). -->
<script lang="ts">
  import { untrack } from "svelte";

  import type { AppState } from "../state/app.svelte";
  import { undoController } from "./undo-state.svelte";

  let { app }: { app: AppState } = $props();

  // svelte-ignore state_referenced_locally
  const undo = undoController(app);
  const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);
  const keys = { undo: mac ? "⌘Z" : "Ctrl+Z", redo: mac ? "⇧⌘Z" : "Ctrl+Shift+Z" };

  // Another repository: its own operations, no hint of the last one.
  $effect(() => {
    void app.set.active;
    untrack(() => void undo.switched());
  });
  // What the views changed underneath (a reload) may be an operation too.
  $effect(() => {
    void app.reloadCount;
    untrack(() => void undo.refresh(true));
  });
</script>

{#if undo.hint}
  <span class="undo-hint" class:refused={undo.hint.refused} data-testid="undo-hint" role="status">
    <span data-testid="undo-hint-text">{undo.hint.text}</span>
    {#if undo.hint.offer === "undo"}
      <button class="link" data-testid="undo-hint-undo" title={keys.undo} disabled={undo.busy} onclick={undo.undo}>Undo</button>
    {:else if undo.hint.offer === "redo"}
      <button class="link" data-testid="undo-hint-redo" title={keys.redo} disabled={undo.busy} onclick={undo.redo}>Redo</button>
    {/if}
    <button class="link close" aria-label="Dismiss" onclick={() => undo.dismiss()}>×</button>
  </span>
{/if}

<style>
  .undo-hint {
    display: inline-flex;
    align-items: center;
    gap: var(--rt-space-3);
    color: var(--rt-fg);
    min-width: 0;
  }
  .undo-hint > span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .refused {
    color: var(--rt-danger);
  }
  .link {
    border: none;
    background: none;
    padding: 0;
    color: var(--rt-accent, inherit);
    font: inherit;
    cursor: pointer;
    text-decoration: underline;
  }
  .close {
    text-decoration: none;
    color: var(--rt-fg-muted);
  }
</style>

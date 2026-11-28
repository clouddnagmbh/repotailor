<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<!-- Wave 8: "Back to <branch>" in the status bar, next to the Undo hint. Nothing is rendered
     while there is no other branch to go back to. -->
<script lang="ts">
  import { untrack } from "svelte";

  import type { AppState } from "../state/app.svelte";
  import { backController } from "./back-state.svelte";

  let { app }: { app: AppState } = $props();

  // svelte-ignore state_referenced_locally
  const back = backController(app);
  const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);

  // A switch ends in a reload; another repository has its own previous branch.
  $effect(() => {
    void app.reloadCount;
    void app.set.active;
    untrack(() => void back.refresh());
  });
</script>

{#if back.label}
  <button
    class="back"
    data-testid="back-hint"
    title={mac ? "⌘⇧B" : "Ctrl+Shift+B"}
    disabled={back.busy}
    onclick={back.switchBack}>↩ {back.label}</button
  >
{/if}

<style>
  .back {
    border: none;
    background: none;
    padding: 0;
    color: var(--rt-accent, inherit);
    font: inherit;
    cursor: pointer;
    text-decoration: underline;
    white-space: nowrap;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .back:disabled {
    opacity: 0.6;
  }
</style>

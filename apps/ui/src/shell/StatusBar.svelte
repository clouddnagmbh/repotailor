<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 8, strand A: the status bar says, in plain words, what the last action did and offers
     "Undo" (⌘Z); errors are one line with the cause. In the middle the clock of the time
     machine; on the right the small items of the LFS and terminal strands and of add-ons. The
     path of the repository is in the tooltip of its tab. -->
<script lang="ts">
  import type { AppState } from "../state/app.svelte";
  import LfsStatus from "../lfs/LfsStatus.svelte";
  import TerminalStatus from "../terminal/TerminalStatus.svelte";
  import UndoHint from "../undo/UndoHint.svelte";
  import TimeClock from "./TimeClock.svelte";

  let { app }: { app: AppState } = $props();
</script>

<footer class="status" aria-label="Status">
  <div class="left">
    {#if app.error}
      <span class="error" role="alert">{app.error}</span>
    {/if}
    <!-- Wave 2, strand B: "Undo" for a few seconds after each operation, and the shortcuts. -->
    <UndoHint {app} />
  </div>
  <TimeClock {app} />
  <div class="right">
    <!-- Wave 3, strand E: a running LFS transfer. -->
    <LfsStatus {app} />
    <!-- Wave 7, strand A: the entry of the built-in terminal (only when it is switched on). -->
    <TerminalStatus {app} />
    <!-- Wave 6 follow-up and wave 8: the status items of add-ons; nothing is rendered without any. -->
    {#each app.region("status") as item (item.id)}
      <span class="addon-item" data-testid="status-item-{item.id}"><item.component {app} /></span>
    {/each}
    {#if app.backend.kind === "mock"}
      <span class="kind">mock backend</span>
    {/if}
  </div>
</footer>

<style>
  .status {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
    align-items: center;
    gap: var(--rt-space-5);
    padding: 0 var(--rt-space-5);
    border-top: 1px solid var(--rt-border);
    background: var(--rt-bg-panel);
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
    min-height: 24px;
  }
  .left,
  .right {
    display: flex;
    align-items: center;
    gap: var(--rt-space-5);
    min-width: 0;
  }
  .right {
    justify-content: flex-end;
  }
  .error {
    color: var(--rt-danger);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .addon-item {
    display: inline-flex;
    align-items: center;
  }
  .kind {
    font-family: var(--rt-font-mono);
    color: var(--rt-fg-subtle);
  }
</style>

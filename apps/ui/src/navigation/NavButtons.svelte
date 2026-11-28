<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<!-- Wave 8: the back and forward buttons for the views of the active tab. -->
<script lang="ts">
  import type { AppState } from "../state/app.svelte";
  import { navigationOf } from "./navigation.svelte";

  let { app }: { app: AppState } = $props();

  // svelte-ignore state_referenced_locally
  const nav = navigationOf(app);
  const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);
</script>

<span class="nav" role="group" aria-label="History">
  <button
    class="step"
    data-testid="nav-back"
    aria-label="Back"
    title="Back ({mac ? '⌘[' : 'Alt+←'})"
    disabled={!nav.canBack}
    onclick={() => nav.back()}>‹</button
  >
  <button
    class="step"
    data-testid="nav-forward"
    aria-label="Forward"
    title="Forward ({mac ? '⌘]' : 'Alt+→'})"
    disabled={!nav.canForward}
    onclick={() => nav.forward()}>›</button
  >
</span>

<style>
  .nav {
    display: inline-flex;
    gap: 2px;
  }
  .step {
    border: none;
    background: none;
    color: var(--rt-fg-muted);
    border-radius: var(--rt-radius-md);
    width: 22px;
    height: 22px;
    align-self: center;
    line-height: 1;
    font-size: 16px;
  }
  .step:hover:not(:disabled) {
    background: var(--rt-bg-hover);
    color: var(--rt-fg);
  }
  .step:disabled {
    opacity: 0.4;
  }
</style>

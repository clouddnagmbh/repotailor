<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<!-- Wave 8: the back and forward buttons of the context bar (region `toolbar`, left). Mounted
     while the bar is, it also records the views of the shell into the window's history and
     listens for the mouse's back and forward buttons. -->
<script lang="ts">
  import { getGitViews } from "@tailor-kit/git-ui";
  import { untrack } from "svelte";

  import { shortcutLabel } from "../shortcuts";
  import type { AppState } from "../state/app.svelte";
  import { navigatorOf } from "./navigator.svelte";

  let { app }: { app: AppState } = $props();

  // svelte-ignore state_referenced_locally
  const nav = navigatorOf(app);
  const views = getGitViews();
  nav.attach(views);
  const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);

  $effect(() => {
    const current = views.current;
    const tab = app.set.active;
    untrack(() => nav.observe(current, tab));
  });
  $effect(() => {
    const open = app.set.tabs.map((t) => t.id);
    untrack(() => nav.tabs(open));
  });
</script>

<svelte:window onmousedown={(e) => nav.mouse(e)} onmouseup={(e) => nav.mouse(e)} />

<span class="nav" role="group" aria-label="History">
  <button
    class="step"
    data-testid="nav-back"
    aria-label="Back"
    title="Back ({shortcutLabel('nav-back', mac)})"
    disabled={!nav.canBack}
    onclick={() => void nav.back()}>‹</button
  >
  <button
    class="step"
    data-testid="nav-forward"
    aria-label="Forward"
    title="Forward ({shortcutLabel('nav-forward', mac)})"
    disabled={!nav.canForward}
    onclick={() => void nav.forward()}>›</button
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

<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 8, strand A: the clock in the status bar: the last point of the time machine ("Time
     machine, last point 2 min ago"); one click opens the timeline. Reads only. -->
<script lang="ts">
  import { getGitViews } from "@tailor-kit/git-ui";
  import { Icon } from "@tailor-kit/ui";
  import { onMount, untrack } from "svelte";

  import type { AppState } from "../state/app.svelte";
  import { ago } from "./feedback";

  let { app }: { app: AppState } = $props();

  const views = getGitViews();
  let last = $state<number | null>(null);
  let now = $state(Math.floor(Date.now() / 1000));

  async function read() {
    const id = app.set.active;
    if (!id) {
      last = null;
      return;
    }
    try {
      const page = await app.backend.timeMachine.timeline({ limit: 1 });
      if (app.set.active === id) last = page.entries[0]?.time ?? null;
    } catch {
      last = null;
    }
  }

  $effect(() => {
    void app.set.active;
    void app.reloadCount;
    untrack(() => void read());
  });
  onMount(() => {
    const t = setInterval(() => {
      now = Math.floor(Date.now() / 1000);
      void read();
    }, 30_000);
    return () => clearInterval(t);
  });

  const text = $derived(last === null ? "Time machine" : `Time machine, last point ${ago(last, now)}`);
</script>

{#if app.activeTab}
  <button class="clock" data-testid="status-clock" title="Open the time machine: go back to any earlier state" onclick={() => views.open({ kind: "extension", id: "timemachine/timeline", props: {} })}>
    <Icon name="history" size="sm" />
    <span>{text}</span>
  </button>
{/if}

<style>
  .clock {
    display: inline-flex;
    align-items: center;
    gap: var(--rt-space-3);
    height: 18px;
    padding: 0 var(--rt-space-3);
    border: none;
    border-radius: var(--rt-radius-sm);
    background: none;
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
    cursor: pointer;
  }
  .clock:hover {
    background: var(--rt-bg-hover);
    color: var(--rt-fg);
  }
</style>

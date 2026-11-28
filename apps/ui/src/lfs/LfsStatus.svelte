<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 3, strand E: a running LFS transfer in the status bar ("Downloading 2 of 5 LFS files
     (3.1 MB of 12 MB)"), also one a checkout started. Nothing while none runs. -->
<script lang="ts">
  import { untrack } from "svelte";

  import type { AppState } from "../state/app.svelte";
  import { lfsStore, progressText } from "./lfs-state.svelte";

  let { app }: { app: AppState } = $props();

  // svelte-ignore state_referenced_locally
  const store = lfsStore(app);
  // Another repository or a reload: does it use LFS (then the store watches its transfers)?
  $effect(() => {
    const id = app.activeTab?.id;
    void app.reloadCount;
    if (id) untrack(() => store.get(id));
  });
</script>

{#if store.progress}
  <span class="lfs-progress" data-testid="lfs-status" role="status">
    {progressText(store.progress)}
    <span class="bar" style:width="{Math.round((100 * store.progress.bytes_done) / Math.max(1, store.progress.bytes))}%"></span>
  </span>
{/if}

<style>
  .lfs-progress {
    position: relative;
    font-variant-numeric: tabular-nums;
    padding-bottom: 2px;
  }
  .bar {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 2px;
    background: var(--rt-accent);
  }
</style>

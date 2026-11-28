<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The history, the default of the main area while the working tree is clean: the commit graph is the
     middle. Shift+click selects a range ("Squash 3 commits", "Cherry-pick 3", "Compare" in the
     context menu), a drag shows what the drop would do. -->
<script lang="ts">
  import GraphView from "@tailor-kit/git-ui/graph/GraphView.svelte";
  import { Banner } from "@tailor-kit/ui";

  import type { AppState } from "../state/app.svelte";
  import { changesFor } from "./changes.svelte";

  let { app }: { app: AppState } = $props();
  // svelte-ignore state_referenced_locally
  const s = changesFor(app);
</script>

<section class="history" data-testid="history-main" aria-label="History of {app.activeTab?.name ?? 'the repository'}">
  {#if s.result}
    <div class="result" data-testid="git-result"><Banner tone="ok" dismissible dismissLabel="Dismiss" ondismiss={() => (s.result = null)}>{s.result}</Banner></div>
  {/if}
  <GraphView multi dropLabels />
</section>

<style>
  .result {
    padding: var(--rt-space-4) var(--rt-space-5) 0;
  }
  .history {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: var(--rt-surface-1);
  }
</style>

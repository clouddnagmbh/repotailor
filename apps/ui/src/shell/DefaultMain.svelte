<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 8, strand A: what the main area shows when no view is open. It is never empty: the
     first entry of the `main` region whose condition holds (strand C registers "changes" for a
     dirty working tree and "history" for a clean one). Until that strand is in, the kit's own
     views stand in: the changes of the working copy when there are some, else the graph. -->
<script lang="ts">
  import { GitViewHost, GitViews } from "@tailor-kit/git-ui";
  import { untrack } from "svelte";

  import type { AppState } from "../state/app.svelte";
  import type { WorkspaceState } from "./workspace.svelte";

  let { app, ws }: { app: AppState; ws: WorkspaceState } = $props();

  const entry = $derived(app.region("main")[0]);

  /** The stand-in views never close (there is nothing to go back to from the default view). */
  class FixedViews extends GitViews {
    override close(): void {}
  }
  const fallback = new FixedViews();
  $effect(() => {
    const dirty = ws.changes > 0;
    void app.set.active;
    untrack(() => {
      fallback.current = dirty ? { kind: "changes" } : { kind: "graph" };
    });
  });
</script>

<div class="default" data-testid="default-view" data-view={entry ? entry.id : fallback.current?.kind}>
  {#if entry}
    <entry.component {app} />
  {:else}
    <GitViewHost views={fallback} />
  {/if}
</div>

<style>
  .default {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }
  /* The stand-in views need no title bar of their own: the sidebar and the context bar say where you are. */
  .default :global(.git-view > header) {
    display: none;
  }
</style>

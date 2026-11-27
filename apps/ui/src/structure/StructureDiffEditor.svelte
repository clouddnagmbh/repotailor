<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<!-- The "Structure" editor of a file's diff (`ExtensionFileEditor` of kind `diff`): the file as
     a tree of what was added, removed, changed or moved, from the differ plugin that claims the
     path. "Ignore formatting" hides layout-only changes. When the plugin cannot answer, the
     reason is shown and the line diff is one click away. -->
<script lang="ts">
  import { BackendError } from "../commands/backend";
  import type { StructureDiff } from "../commands/types";
  import { structureBackend } from "./holder";
  import StructureTree from "./StructureTree.svelte";
  import { count, withoutFormatting } from "./tree";

  let {
    path,
    from,
    to,
    close,
  }: {
    path: string;
    from: string;
    to: string | null;
    close: () => void;
  } = $props();

  let result = $state<StructureDiff | null>(null);
  let error = $state<string | null>(null);
  let ignoreFormatting = $state(true);

  $effect(() => {
    result = null;
    error = null;
    const request = { path, from, ...(to === null ? {} : { to }) };
    void structureBackend()
      .plugins.diff(request)
      .then(
        (r) => (result = r),
        (e) => (error = BackendError.from(e).message),
      );
  });

  const nodes = $derived(result ? (ignoreFormatting ? withoutFormatting(result.nodes) : result.nodes) : []);
  const reformatted = $derived(result ? count(result.nodes, "reformatted") : 0);
</script>

<div class="structure" data-testid="structure-diff">
  {#if error}
    <p class="notice" role="alert" data-testid="structure-error">{error}</p>
    <button type="button" onclick={close}>Show lines</button>
  {:else if !result}
    <p class="notice" role="status">Reading structure…</p>
  {:else if result.fallback}
    <p class="notice" role="status" data-testid="structure-fallback">
      The structure view is not available for {path}: {result.fallback}. The line diff shows the changes.
    </p>
    <button type="button" onclick={close}>Show lines</button>
  {:else}
    <div class="bar">
      <button type="button" onclick={close}>Lines</button>
      <span class="current" aria-current="true">Structure ({result.differ})</span>
      <label class="check">
        <input type="checkbox" bind:checked={ignoreFormatting} data-testid="structure-ignore-formatting" />
        Ignore formatting{reformatted > 0 ? ` (${reformatted})` : ""}
      </label>
    </div>
    {#if nodes.length === 0}
      <p class="notice" data-testid="structure-empty">No structural changes.</p>
    {:else}
      <StructureTree {nodes} />
    {/if}
  {/if}
</div>

<style>
  .structure {
    padding: var(--rt-space-4) var(--rt-space-5);
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
    overflow: auto;
  }
  .bar {
    display: flex;
    gap: var(--rt-space-4);
    align-items: center;
  }
  .current {
    font-weight: 600;
  }
  .check {
    display: flex;
    gap: var(--rt-space-2);
    align-items: center;
    margin-left: auto;
  }
  .notice {
    margin: 0;
    color: var(--rt-fg-muted);
  }
</style>

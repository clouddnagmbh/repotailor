<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The nodes of a structure diff, nested; changed nodes show before and after. -->
<script lang="ts">
  import type { StructureNode } from "../commands/types";
  import { CHANGE_LABEL } from "./tree";
  import StructureTree from "./StructureTree.svelte";

  let { nodes }: { nodes: StructureNode[] } = $props();
</script>

<ul class="tree">
  {#each nodes as node (node.address + node.change)}
    <li data-testid="structure-node" data-change={node.change}>
      <div class="row {node.change}">
        <span class="badge" title={CHANGE_LABEL[node.change]}>{CHANGE_LABEL[node.change]}</span>
        <span class="label">{node.label}</span>
        {#if node.old || node.new}
          <span class="lines">
            {#if node.old}-{node.old.start}{node.old.end !== node.old.start ? `–${node.old.end}` : ""}{/if}
            {#if node.new}+{node.new.start}{node.new.end !== node.new.start ? `–${node.new.end}` : ""}{/if}
          </span>
        {/if}
      </div>
      {#if node.before !== undefined || node.after !== undefined}
        <div class="values">
          {#if node.before !== undefined}<code class="before">{node.before}</code>{/if}
          {#if node.after !== undefined}<code class="after">{node.after}</code>{/if}
        </div>
      {/if}
      {#if node.children?.length}
        <StructureTree nodes={node.children} />
      {/if}
    </li>
  {/each}
</ul>

<style>
  .tree {
    list-style: none;
    margin: 0;
    padding-left: var(--rt-space-5);
  }
  .row {
    display: flex;
    gap: var(--rt-space-3);
    align-items: baseline;
    padding: 1px 0;
  }
  .badge {
    font-size: var(--rt-text-small);
    min-width: 5.5em;
    color: var(--rt-fg-muted);
  }
  .added .badge {
    color: var(--rt-success, #1a7f37);
  }
  .removed .badge {
    color: var(--rt-danger, #c0392b);
  }
  .changed .badge,
  .moved .badge {
    color: var(--rt-warning, #9a6700);
  }
  .label {
    font-family: var(--rt-font-mono, monospace);
  }
  .lines {
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
  }
  .values {
    display: flex;
    flex-direction: column;
    padding-left: 6.5em;
    font-size: var(--rt-text-small);
  }
  .before {
    color: var(--rt-danger, #c0392b);
    text-decoration: line-through;
  }
  .after {
    color: var(--rt-success, #1a7f37);
  }
</style>

<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Before and after of a rewrite (wave 8, V4): the commits as they are now next to the commits as the
     dry run would leave them (`DryRun.graph`). Commits that are new are marked; nothing in the
     repository has changed. -->
<script lang="ts">
  import type { DryRun } from "../commands/types";

  /** `before`: the commits now, oldest first. `count`: how many commits the result has. */
  let { before, dry, count }: { before: { oid: string; subject: string }[]; dry: DryRun; count: number } = $props();

  const known = $derived(new Set(before.map((c) => c.oid)));
  const after = $derived(
    dry.graph.commits
      .slice(0, count)
      .reverse()
      .map((c) => ({ oid: c.oid, subject: c.summary, isNew: !known.has(c.oid) })),
  );
</script>

<div class="ba" data-testid="before-after">
  <section aria-label="Before" data-testid="before">
    <h4>Before <span class="n">{before.length} commits</span></h4>
    <ol>
      {#each before as c (c.oid)}
        <li data-testid="before-commit"><code>{c.oid.slice(0, 7)}</code> {c.subject}</li>
      {/each}
    </ol>
  </section>
  <section aria-label="After" data-testid="after">
    <h4>After <span class="n">{after.length} {after.length === 1 ? "commit" : "commits"}</span></h4>
    <ol>
      {#each after as c (c.oid)}
        <li data-testid="after-commit" class:new={c.isNew}><code>{c.oid.slice(0, 7)}</code> {c.subject}{#if c.isNew}<span class="tag">new</span>{/if}</li>
      {/each}
    </ol>
  </section>
</div>

<style>
  .ba {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--rt-space-5);
  }
  h4 {
    margin: 0 0 var(--rt-space-3);
    font: var(--rt-font-caption);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--rt-fg-muted);
  }
  .n {
    font-weight: normal;
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-1);
    font: var(--rt-font-small);
  }
  li {
    padding: var(--rt-space-2) var(--rt-space-3);
    border-radius: var(--rt-radius-sm);
    background: var(--rt-surface-sunken);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  li.new {
    background: var(--rt-diff-add-bg);
  }
  code {
    color: var(--rt-fg-muted);
  }
  .tag {
    margin-left: var(--rt-space-3);
    color: var(--rt-ok-fg);
  }
</style>

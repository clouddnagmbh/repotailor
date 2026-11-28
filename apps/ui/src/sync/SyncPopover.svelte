<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 8, strand D (docs/wellen/welle-8.md, 7.1 and 7.2): the popover of the sync cluster. It
     lists the commits of the side that was clicked (subject, author, age; at most 200 per side,
     the rest as "+n"), the files, and the plan of the action with the Git command it stands for.
     Enter runs the main action. "Preview" is the dry run of the same action; after running, the
     undo is in the status bar. A branch that went apart shows the picture with one card per
     way: pull and merge, pull with rebase, compare. A force push is never an option here
     unless the branch was rewritten after its push, and then only with its lease and backup
     (wave 3). Errors never open a dialog; they stay at the cluster. -->
<script lang="ts">
  import type { GitAction, GitChangedFile, GitPlan } from "@tailor-kit/git-ui/types";
  import { Button, Icon } from "@tailor-kit/ui";

  import ForcePushDialog from "../lease/ForcePushDialog.svelte";
  import type { CommitBrief, SyncOverview } from "../commands/types";
  import DivergeDiagram from "./DivergeDiagram.svelte";
  import { ago, explain, hiddenCount, plural, remoteOf, stateOf } from "./model";
  import type { SyncStore } from "./store.svelte";

  let { store }: { store: SyncStore } = $props();

  const o = $derived(store.overview as SyncOverview);
  const diverged = $derived(o.ahead > 0 && o.behind > 0);
  const upstream = $derived(o.upstream ?? "");
  let picked = $state<"in" | "out" | null>(null);
  $effect(() => {
    picked = store.popover === "in" ? "in" : store.popover === "out" ? "out" : null;
  });
  const showIn = $derived(o.behind > 0 && (picked === null || picked === "in" || !diverged));
  const showOut = $derived(o.ahead > 0 && (picked === null || picked === "out" || !diverged));

  let plans = $state<Record<string, GitPlan | null>>({});
  let incomingFiles = $state<GitChangedFile[] | null>(null);
  let outgoingFiles = $state<GitChangedFile[] | null>(null);
  let panel: HTMLDivElement | undefined = $state();

  const git = () => store.app.backend.git;
  const ACTIONS: Record<string, GitAction> = {
    pull: { action: "pull" },
    rebase: { action: "pull-rebase" },
    push: { action: "push" },
  };

  // The plans and the files come after the first paint: the lists above are the core's overview.
  $effect(() => {
    const id = `${o.branch}@${o.upstream}@${o.ahead}/${o.behind}`;
    void id;
    plans = {};
    incomingFiles = null;
    outgoingFiles = null;
    let live = true;
    const wanted = diverged ? ["pull", "rebase"] : o.behind > 0 ? ["pull"] : o.ahead > 0 ? ["push"] : [];
    for (const key of wanted) {
      git()
        .plan(ACTIONS[key]!)
        .then((p) => live && (plans[key] = p))
        .catch(() => live && (plans[key] = null));
    }
    if (o.behind > 0 && o.upstream) {
      git()
        .changes(o.base ?? null, o.upstream)
        .then((f) => live && (incomingFiles = f))
        .catch(() => live && (incomingFiles = []));
    }
    if (o.ahead > 0 && o.upstream) {
      git()
        .changes(o.base ?? o.upstream, o.branch)
        .then((f) => live && (outgoingFiles = f))
        .catch(() => live && (outgoingFiles = []));
    }
    return () => (live = false);
  });

  $effect(() => {
    panel?.querySelector<HTMLElement>("[data-autofocus]")?.focus();
  });

  function keydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      store.popover = null;
    }
  }

  const rewritten = $derived(store.lease.rewritten);
  async function forcePush() {
    store.popover = null;
    const done = await store.app.showDialog({
      title: "Force push with lease",
      width: 560,
      component: ForcePushDialog,
      props: { backend: store.app.backend },
    });
    if (done === true) await store.app.reload();
  }

  const syncState = $derived(stateOf(o, { remote: store.remote }));
  const fileName = (path: string) => path.replace(/^\//, "");
</script>

{#snippet commits(list: CommitBrief[], total: number, side: string, label: string)}
  <section class="side" data-testid="sync-commits-{side}" aria-label={label}>
    <h3>{label}</h3>
    <ul>
      {#each list as c (c.id)}
        <li data-testid="sync-commit">
          <span class="subject">{c.summary}</span>
          <span class="meta">{c.author} · {ago(store.now, c.unix)}</span>
        </li>
      {/each}
      {#if hiddenCount(total, list.length) > 0}
        <li class="more" data-testid="sync-more">+{hiddenCount(total, list.length)} more</li>
      {/if}
    </ul>
  </section>
{/snippet}

{#snippet files(list: GitChangedFile[] | null, side: string)}
  {#if list === null}
    <p class="muted" data-testid="sync-files-{side}">Reading the files…</p>
  {:else if list.length > 0}
    <p class="files" data-testid="sync-files-{side}">
      <span class="muted">{plural(list.length, "file")}:</span>
      {#each list.slice(0, 6) as f (f.path)}
        <code class:both={o.touched_both.includes(f.path)}>{fileName(f.path)}</code>
      {/each}
      {#if list.length > 6}<span class="muted">+{list.length - 6}</span>{/if}
    </p>
  {/if}
{/snippet}

{#snippet command(p: GitPlan | null | undefined)}
  {#if p?.blocked}
    <p class="blocked" data-testid="sync-blocked">{p.blocked.message}</p>
  {:else if p?.command?.length}
    <p class="command"><code data-testid="sync-command">{p.command.join("  &&  ")}</code></p>
  {/if}
{/snippet}

<div
  class="pop"
  role="dialog"
  aria-label="Sync {o.branch} with {upstream}"
  tabindex="-1"
  data-testid="sync-popover"
  data-state={syncState}
  bind:this={panel}
  onkeydown={keydown}
>
  <header>
    <span class="names"><Icon name="branch" size="sm" /> <b>{o.branch}</b> <span class="muted">⇄</span> <b>{upstream}</b></span>
    <span class="muted" data-testid="sync-fetched">{o.fetched_at ? `Fetched ${ago(store.now, o.fetched_at)}` : "Not fetched yet"}</span>
  </header>

  {#if diverged}
    <p class="explain" data-testid="sync-explain">{explain(o)}</p>
    <div class="picture">
      <DivergeDiagram ahead={o.ahead} behind={o.behind} upstream={upstream} branch={o.branch} base={o.base} touched={o.touched_both} {picked}
        onpick={(s) => (picked = picked === s ? null : s)} />
      {#if o.touched_both.length > 0}
        <p class="hot" data-testid="sync-touched">
          Both changed: {#each o.touched_both as f (f)}<code>{fileName(f)}</code>{/each}
        </p>
      {/if}
    </div>
  {/if}

  {#if showIn}
    {@render commits(o.incoming, o.behind, "in", `↓ ${plural(o.behind, "commit")} from ${upstream}`)}
    {@render files(incomingFiles, "in")}
  {/if}
  {#if showOut}
    {@render commits(o.outgoing, o.ahead, "out", `↑ ${plural(o.ahead, "commit")} to send`)}
    {@render files(outgoingFiles, "out")}
  {/if}

  {#if diverged}
    <div class="options" role="group" aria-label="Ways to bring both together">
      <article class="option" data-testid="sync-option-merge">
        <h4>Pull and merge</h4>
        <p class="muted">Keeps both histories and adds one merge commit.</p>
        <DivergeDiagram ahead={o.ahead} behind={o.behind} mode="merge" upstream={upstream} branch={o.branch} base={o.base} />
        {@render command(plans.pull)}
        <div class="row">
          <Button variant="primary" size="sm" data-autofocus data-testid="sync-run-merge" disabled={Boolean(plans.pull?.blocked)} onclick={() => store.apply(ACTIONS.pull!, "resolve")}>Pull (merge)</Button>
          <Button size="sm" data-testid="sync-preview-merge" onclick={() => store.preview(ACTIONS.pull!)}>Preview</Button>
        </div>
      </article>
      <article class="option" data-testid="sync-option-rebase">
        <h4>Pull with rebase</h4>
        <p class="muted">Puts your {plural(o.ahead, "commit")} on top of the server's. Your commits get new ids.</p>
        <DivergeDiagram ahead={o.ahead} behind={o.behind} mode="rebase" upstream={upstream} branch={o.branch} base={o.base} />
        {@render command(plans.rebase)}
        <div class="row">
          <Button size="sm" data-testid="sync-run-rebase" disabled={Boolean(plans.rebase?.blocked)} onclick={() => store.apply(ACTIONS.rebase!, "resolve")}>Pull with rebase</Button>
          <Button size="sm" data-testid="sync-preview-rebase" onclick={() => store.preview(ACTIONS.rebase!)}>Preview</Button>
        </div>
      </article>
      <article class="option" data-testid="sync-option-compare">
        <h4>Compare first</h4>
        <p class="muted">Look at what differs, file by file, before you decide.</p>
        <div class="row">
          <Button size="sm" icon="compare" data-testid="sync-run-compare" onclick={() => store.openCompare(o.branch, upstream)}>Compare</Button>
        </div>
      </article>
      {#if rewritten}
        <article class="option rewritten" data-testid="sync-option-force">
          <h4>You rewrote this branch</h4>
          <p class="muted">The server still has the old version. Replace it with your lease and a backup.</p>
          <div class="row">
            <Button size="sm" variant="danger" data-testid="sync-run-force" onclick={forcePush}>Force push with lease…</Button>
          </div>
        </article>
      {/if}
    </div>
  {:else if o.behind > 0}
    {@render command(plans.pull)}
    <div class="row">
      <Button variant="primary" icon="pull" data-autofocus data-testid="sync-run" disabled={Boolean(plans.pull?.blocked)} onclick={() => store.apply(ACTIONS.pull!, "pull")}>Pull ↓{o.behind}</Button>
      <Button data-testid="sync-preview" onclick={() => store.preview(ACTIONS.pull!)}>Preview</Button>
      <Button variant="ghost" icon="compare" data-testid="sync-compare" onclick={() => store.openCompare(o.branch, upstream)}>Compare</Button>
    </div>
  {:else if o.ahead > 0}
    {@render command(plans.push)}
    <div class="row">
      <Button variant="primary" icon="push" data-autofocus data-testid="sync-run" disabled={Boolean(plans.push?.blocked)} onclick={() => store.apply(ACTIONS.push!, "push")}>Push ↑{o.ahead}</Button>
      <Button variant="ghost" icon="compare" data-testid="sync-compare" onclick={() => store.openCompare(o.branch, upstream)}>Compare</Button>
    </div>
  {/if}
</div>

<style>
  .pop {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    z-index: var(--rt-z-popover, 40);
    width: min(520px, 90vw);
    max-height: min(640px, 80vh);
    overflow: auto;
    padding: var(--rt-space-3, 12px);
    background: var(--rt-bg-panel);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-lg, 10px);
    box-shadow: var(--rt-elev-3, 0 8px 24px rgb(0 0 0 / 0.25));
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-2, 8px);
    outline: none;
    font: var(--rt-font-small, 13px/1.4 system-ui);
  }
  header {
    display: flex;
    justify-content: space-between;
    gap: var(--rt-space-3, 12px);
    align-items: baseline;
  }
  .names {
    display: inline-flex;
    gap: 6px;
    align-items: center;
  }
  .muted {
    color: var(--rt-fg-muted);
  }
  .explain {
    margin: 0;
  }
  .picture {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .hot {
    margin: 0;
    color: var(--rt-danger-fg, #c0392b);
  }
  code {
    font-family: var(--rt-font-mono, monospace);
    font-size: 12px;
    margin-right: 6px;
  }
  code.both {
    color: var(--rt-danger-fg, #c0392b);
  }
  h3 {
    margin: 0 0 4px;
    font-size: 12px;
    color: var(--rt-fg-muted);
    font-weight: var(--rt-weight-semibold, 600);
  }
  h4 {
    margin: 0;
    font-size: 13px;
  }
  .side ul {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 168px;
    overflow: auto;
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md, 6px);
  }
  .side li {
    display: flex;
    justify-content: space-between;
    gap: var(--rt-space-3, 12px);
    padding: 4px 8px;
  }
  .side li + li {
    border-top: 1px solid var(--rt-border);
  }
  .subject {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta,
  .more {
    color: var(--rt-fg-muted);
    white-space: nowrap;
  }
  .files {
    margin: 0;
  }
  .command {
    margin: 0;
    padding: 6px 8px;
    background: var(--rt-surface-sunken, var(--rt-bg));
    border-radius: var(--rt-radius-md, 6px);
    overflow-x: auto;
  }
  .command code {
    margin: 0;
  }
  .blocked {
    margin: 0;
    color: var(--rt-warn-fg, #a15c00);
  }
  .options {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: var(--rt-space-2, 8px);
  }
  .option {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: var(--rt-space-2, 8px);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md, 6px);
  }
  .option.rewritten {
    border-color: var(--rt-danger-border, var(--rt-border));
  }
  .option p {
    margin: 0;
  }
  .row {
    display: flex;
    gap: var(--rt-space-2, 8px);
    margin-top: auto;
  }
</style>

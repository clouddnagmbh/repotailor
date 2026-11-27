<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<!-- The view "Stacked branches" (wave 3, strand C): every stack from the bottom up with how far
     each branch is ahead of its parent and the server, "needs a restack" and the pull request
     state; a branch on top of the stack, restack with a preview first, push the stack, open the
     chain of pull requests; below it Git-Flow (set up, start, finish). Every write is one
     operation: ⌘/Ctrl+Z takes it back. -->
<script lang="ts">
  import type { ExtensionGitViewProps } from "@tailor-kit/git-ui";
  import { Badge, Banner, Button, EmptyState, Select, Spinner, TextField } from "@tailor-kit/ui";

  import type { FlowKind } from "../commands/types";
  import { needing, type StacksStore, unsent } from "./stacks-state.svelte";

  let { props }: ExtensionGitViewProps = $props();
  const store = $derived(props.store as StacksStore | undefined);

  let newName = $state("");
  let newParent = $state("");
  let trackBranch = $state("");
  let trackParent = $state("");
  let flowName = $state("");
  let flowKind = $state<FlowKind>("feature");

  const tops = $derived((store?.stacks ?? []).map((s) => s.branches[s.branches.length - 1]?.name ?? s.trunk));
  const parents = $derived([...new Set([...(store?.stacks ?? []).flatMap((s) => [s.trunk, ...s.branches.map((b) => b.name)])])]);
  $effect(() => {
    if (store?.parentHint) newParent = store.parentHint;
    else if (!newParent && tops[0]) newParent = tops[0];
  });
  $effect(() => {
    void store?.refresh();
  });

  const commits = (n: number) => (n === 1 ? "1 commit" : `${n} commits`);
</script>

{#if !store}
  <EmptyState icon="branch" title="Stacked branches" text="Open this view from the Git panel." />
{:else if !store.loaded}
  <div class="loading"><Spinner /> <span>Reading the stacks…</span></div>
{:else}
  <div class="page">
    {#if store.error}<Banner tone="warn" title="That did not work" data-testid="stacks-error">{store.error}</Banner>{/if}
    {#if store.notice}<Banner tone="ok" data-testid="stacks-notice">{store.notice} Undo with ⌘/Ctrl+Z.</Banner>{/if}
    {#each store.problems as p (p)}<Banner tone="warn">{p}</Banner>{/each}

    <h2>Stacked branches</h2>
    {#if store.stacks.length === 0}
      <EmptyState icon="branch" title="No stacks yet" text="Start a branch on top of another below, or stack an existing branch on its parent." />
    {/if}
    {#each store.stacks as stack (stack.branches[0]?.name)}
      {@const behind = needing(stack)}
      {@const send = unsent(stack)}
      <section class="stack" data-testid="stack" data-trunk={stack.trunk}>
        <header>
          <span class="trunk">{stack.trunk}</span>
          <span class="muted">is the trunk; the stack grows upwards</span>
          <span class="spacer"></span>
          {#if behind.length > 0}
            <Button size="sm" variant="primary" icon="sync" disabled={store.busy} onclick={() => store.preview(behind[0]!.parent ?? behind[0]!.name)} data-testid="stack-restack">Restack…</Button>
          {/if}
          <Button size="sm" icon="upload" disabled={store.busy || send.length === 0} onclick={() => store.push(stack.branches[0]!.name)} data-testid="stack-push">Push stack</Button>
          <Button size="sm" icon="pull-request" disabled={store.busy} onclick={() => store.pullRequests(stack.branches[0]!.name)} data-testid="stack-prs">Pull requests</Button>
        </header>
        <ol class="branches">
          {#each [...stack.branches].reverse() as b (b.name)}
            <li data-testid="stack-branch" data-branch={b.name} data-needs-restack={b.needs_restack}>
              <span class="name">{b.name}</span>
              <span class="muted">{commits(b.commits)} on {b.parent ?? stack.trunk}</span>
              {#if b.needs_restack}<Badge value="needs a restack" tone="warn" data-testid="needs-restack" />{/if}
              {#if !b.published}<Badge value="not pushed" tone="neutral" />
              {:else if b.behind_remote > 0}<Badge value="server has {b.behind_remote} other" tone="info" title="A push replaces them with a lease" />{/if}
              {#if b.pull_request}
                <a class="pr" href={b.pull_request.url} target="_blank" rel="noreferrer" data-testid="stack-pr">#{b.pull_request.number} {b.pull_request.state}</a>
              {/if}
            </li>
          {/each}
        </ol>
      </section>
    {/each}

    {#if store.plan}
      {@const dry = store.plan.dry}
      <section class="plan" data-testid="restack-plan">
        <h3>Restack: what would happen</h3>
        <p>{dry.summary}</p>
        <ul>
          {#each dry.refs as r (r.name)}<li data-testid="restack-ref">{r.name.replace("refs/heads/", "")} moves</li>{/each}
        </ul>
        {#each dry.conflicts ?? [] as c (c)}<p class="warn">Conflict in {c}</p>{/each}
        {#each dry.warnings ?? [] as w (w)}<Banner tone="warn">{w}</Banner>{/each}
        <div class="row">
          <Button variant="primary" disabled={store.busy || !!dry.blocked} onclick={() => store.restack()} data-testid="restack-go">Restack</Button>
          <Button variant="ghost" onclick={() => store.cancelPlan()} data-testid="restack-cancel">Cancel</Button>
        </div>
      </section>
    {/if}

    {#if store.chain}
      <section class="chain" data-testid="pr-chain">
        <h3>Pull request chain</h3>
        <ol>
          {#each store.chain as p (p.number)}
            <li data-testid="pr-chain-item"><a href={p.url} target="_blank" rel="noreferrer">#{p.number}</a> into {p.base}</li>
          {/each}
        </ol>
      </section>
    {/if}

    <section class="forms">
      <h3>New branch on the stack</h3>
      <div class="row">
        <TextField label="Name" bind:value={newName} data-testid="stack-new-name" />
        <Select label="On top of" bind:value={newParent} options={parents.map((v) => ({ value: v, label: v }))} data-testid="stack-new-parent" />
        <Button disabled={store.busy || !newName.trim() || !newParent} onclick={() => store.create(newName.trim(), newParent).then((ok) => ok && (newName = ""))} data-testid="stack-new">Create</Button>
      </div>
      <h3>Stack an existing branch</h3>
      <div class="row">
        <TextField label="Branch" bind:value={trackBranch} data-testid="stack-track-branch" />
        <TextField label="Parent" bind:value={trackParent} data-testid="stack-track-parent" />
        <Button variant="secondary" disabled={store.busy || !trackBranch.trim() || !trackParent.trim()} onclick={() => store.track(trackBranch.trim(), trackParent.trim())} data-testid="stack-track">Stack it</Button>
      </div>
    </section>

    <h2>Git-Flow</h2>
    {#if store.flow && !store.flow.initialized}
      <p class="muted">Git-Flow is not set up here. Set up writes the same keys as <code>git flow init</code>, so the command line agrees.</p>
      <Button disabled={store.busy} onclick={() => store.flow && store.flowInit(store.flow)} data-testid="flow-init">Set up Git-Flow</Button>
    {:else if store.flow}
      <p class="muted" data-testid="flow-config">main: {store.flow.master} · develop: {store.flow.develop}</p>
      <div class="row">
        <Select label="Kind" bind:value={flowKind} options={[{ value: "feature", label: "Feature" }, { value: "release", label: "Release" }, { value: "hotfix", label: "Hotfix" }]} data-testid="flow-kind" />
        <TextField label="Name" bind:value={flowName} data-testid="flow-name" />
        <Button disabled={store.busy || !flowName.trim()} onclick={() => store.flowStart(flowKind, flowName.trim())} data-testid="flow-start">Start</Button>
        <Button variant="secondary" disabled={store.busy || !flowName.trim()} onclick={() => store.flowFinish(flowKind, flowName.trim())} data-testid="flow-finish">Finish</Button>
      </div>
    {/if}
  </div>
{/if}

<style>
  .page { padding: 16px; display: flex; flex-direction: column; gap: 12px; overflow: auto; }
  .loading { display: flex; gap: 8px; align-items: center; padding: 16px; }
  h2 { margin: 8px 0 0; font-size: 1.1rem; }
  h3 { margin: 8px 0 4px; font-size: 0.95rem; }
  .stack { border: 1px solid var(--rt-border, #ccc); border-radius: 8px; padding: 8px 12px; }
  .stack header { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .spacer { flex: 1; }
  .trunk { font-weight: 600; }
  .branches { list-style: none; margin: 8px 0 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }
  .branches li { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; padding: 4px 0; }
  .name { font-family: var(--rt-font-mono, monospace); }
  .muted { color: var(--rt-text-muted, #777); }
  .row { display: flex; gap: 8px; align-items: flex-end; flex-wrap: wrap; }
  .plan, .chain { border: 1px dashed var(--rt-border, #ccc); border-radius: 8px; padding: 8px 12px; }
  .warn { color: var(--rt-warn, #b45309); }
</style>

<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 3, strand A: the interactive rebase editor (`rebase/editor`, props `{ request, order? }`).
     The todo of the request, oldest commit first, as `git rebase -i` shows it: each commit is
     picked, reworded, edited, squashed, fixed up or dropped, and the list is reordered by mouse
     (drag a row) or keyboard (Alt+Up/Down). "Autosquash" lets `fixup!` commits fold into the
     commit they name. "Preview" runs the rebase in memory (`RebaseApi.preview`) and shows the
     graph and the refs afterwards; nothing changes until "Start rebase", which is one operation
     (⌘/Ctrl+Z takes it back). `order` prefills the order (a commit dragged in the graph). -->
<script lang="ts">
  import { ago, getGitHost, type ExtensionGitViewProps } from "@tailor-kit/git-ui";
  import { Badge, Banner, Button, Checkbox, Dropdown, EmptyState, Skeleton, Switch, TextArea } from "@tailor-kit/ui";
  import { onDestroy, tick, untrack } from "svelte";

  import type { Backend } from "../commands/backend";
  import type { DryRun, RebaseRequest, RebaseStepKind, RebaseTodo } from "../commands/types";
  import PreviewGraph from "../dryrun/PreviewGraph.svelte";
  import { refLine } from "../dryrun/text";
  import {
    KIND_HELP,
    KIND_KEYS,
    KIND_LABEL,
    KINDS,
    arrange,
    buildRequest,
    changed,
    commitOf,
    moveBy,
    moveRow,
    problem,
    publishedCount,
    rowsFrom,
    setKind,
    setMessage,
    summary,
    takesMessage,
    type EditorRow,
  } from "./model";
  import { applyProposal, type RebasePlanSource } from "./source";
  import { boundRebase } from "./state.svelte";

  let { props, close }: ExtensionGitViewProps = $props();

  const host = getGitHost();
  const backend = host.backend as Backend;
  const store = boundRebase();
  const opened = $derived(props.request as RebaseRequest | undefined);
  const order = $derived(props.order as string[] | undefined);

  let todo = $state<RebaseTodo | null>(null);
  let rows = $state<EditorRow[]>([]);
  let autosquash = $state(false);
  let allowPublished = $state(false);
  let loadError = $state<string | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let previewing = $state(false);
  let dry = $state<DryRun | null>(null);
  let focused = $state(0);
  let dragFrom = $state<number | null>(null);
  let hover = $state<{ index: number; after: boolean } | null>(null);
  let list = $state<HTMLElement>();
  // Plan sources of add-ons (wave 5): none without add-ons, then nothing of this shows.
  const sources: readonly RebasePlanSource[] = store.app.addons.rebasePlanSources ?? [];
  let suggesting = $state<string | null>(null);
  let suggestError = $state<string | null>(null);
  let suggestNotes = $state<string[]>([]);
  let suggested = $state(false);
  let token = 0;
  let firstLoad = true;

  const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

  async function forget(): Promise<void> {
    const old = dry;
    dry = null;
    if (old?.id) await backend.dryRun.discard(old.id).catch(() => {});
  }

  async function load(request: RebaseRequest, squash: boolean): Promise<void> {
    const mine = ++token;
    loadError = null;
    error = null;
    await forget();
    try {
      const t = await backend.rebase.todo({ ...request, autosquash: squash });
      if (mine !== token) return;
      todo = t;
      let next = rowsFrom(t);
      // The order a drop in the graph asked for, once.
      if (firstLoad && order?.length) next = arrange(next, order);
      firstLoad = false;
      rows = next;
      focused = 0;
      allowPublished = false;
      suggested = false;
      suggestError = null;
      suggestNotes = [];
    } catch (e) {
      if (mine === token) {
        todo = null;
        loadError = message(e);
      }
    }
  }

  $effect(() => {
    const r = opened;
    const squash = autosquash;
    if (r) untrack(() => void load(r, squash));
  });

  /** The request the editor sends now. */
  const request = $derived(opened ? buildRequest(opened, rows, { autosquash, allowPublished }) : null);
  const wrong = $derived(problem(rows));
  const shared = $derived(publishedCount(rows));
  const guarded = $derived(todo?.protected ?? null);
  const blocked = $derived(guarded ?? wrong ?? (shared > 0 && !allowPublished ? "Confirm that you want to replace the commits that are on a remote." : null));
  const touched = $derived(todo ? changed(todo, rows) : false);

  /** An edit makes the preview stale. */
  function edit(next: EditorRow[], keep = focused): void {
    rows = next;
    focused = keep;
    void forget();
  }

  /** Asks a source for a plan. A proposal replaces the rows only (Reset brings the todo back);
   *  nothing runs until "Start rebase". A proposal with an unknown or repeated commit is shown, not applied. */
  async function suggest(source: RebasePlanSource): Promise<void> {
    if (!todo || !opened) return;
    suggesting = source.id;
    suggestError = null;
    suggestNotes = [];
    try {
      const proposal = await source.propose(opened, todo);
      const applied = applyProposal(rows, proposal);
      if ("error" in applied) {
        suggestError = applied.error;
      } else {
        edit(applied.rows, 0);
        suggestNotes = applied.notes;
        suggested = true;
      }
    } catch (e) {
      suggestError = message(e);
    } finally {
      suggesting = null;
    }
  }

  function reset(): void {
    if (!todo) return;
    edit(rowsFrom(todo), 0);
    suggested = false;
    suggestError = null;
    suggestNotes = [];
  }

  async function focusRow(commit: string): Promise<void> {
    await tick();
    list?.querySelector<HTMLElement>(`[data-commit="${commit}"] .line`)?.focus();
  }

  function moveTo(from: number, to: number): void {
    if (from === to) return;
    const commit = commitOf(rows[from]!);
    const next = moveRow(rows, from, to);
    edit(next, next.findIndex((r) => commitOf(r) === commit));
  }

  function onKey(e: KeyboardEvent, i: number): void {
    const el = e.target as HTMLElement;
    if (el.closest("textarea, input, select") || el.closest("[role='menu']")) return;
    if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
      e.preventDefault();
      const to = i + (e.key === "ArrowUp" ? -1 : 1);
      if (to < 0 || to >= rows.length) return;
      const commit = commitOf(rows[i]!);
      edit(moveBy(rows, i, e.key === "ArrowUp" ? -1 : 1), to);
      void focusRow(commit);
      return;
    }
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.key === "ArrowUp" || e.key === "ArrowDown") {
      e.preventDefault();
      const to = Math.min(Math.max(i + (e.key === "ArrowUp" ? -1 : 1), 0), rows.length - 1);
      focused = to;
      void focusRow(commitOf(rows[to]!));
      return;
    }
    const kind = KIND_KEYS[e.key.toLowerCase()];
    if (kind) {
      e.preventDefault();
      pickKind(i, kind);
    }
  }

  function pickKind(i: number, kind: RebaseStepKind): void {
    edit(setKind(rows, i, kind), i);
  }

  // ---- mouse ----

  function onDragStart(e: DragEvent, i: number): void {
    dragFrom = i;
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("text/plain", commitOf(rows[i]!));
    }
  }

  function onDragOver(e: DragEvent, i: number): void {
    if (dragFrom === null) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const after = e.clientY > rect.top + rect.height / 2;
    if (hover?.index !== i || hover.after !== after) hover = { index: i, after };
  }

  function onDrop(e: DragEvent, i: number): void {
    if (dragFrom === null) return;
    e.preventDefault();
    const from = dragFrom;
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const target = e.clientY > rect.top + rect.height / 2 ? i + 1 : i;
    endDrag();
    moveTo(from, from < target ? target - 1 : target);
  }

  function endDrag(): void {
    dragFrom = null;
    hover = null;
  }

  // ---- preview and start ----

  async function preview(): Promise<void> {
    if (!request) return;
    previewing = true;
    error = null;
    await forget();
    try {
      dry = await backend.rebase.preview(request);
    } catch (e) {
      error = message(e);
    } finally {
      previewing = false;
    }
  }

  async function start(): Promise<void> {
    if (!request || blocked) return;
    busy = true;
    error = null;
    try {
      await store.baseline();
      // Started as a rebase (not by accepting the dry run), so the hooks `git rebase` runs run
      // too; the preview was the same request.
      void forget();
      const out = await backend.rebase.start(request);
      const stopped = out.stopped ?? undefined;
      // A rebase that stopped shows its progress in place of this view; otherwise this view is done.
      await store.settle(stopped ? { stopped } : null);
      if (!stopped) close();
    } catch (e) {
      error = message(e);
    } finally {
      busy = false;
    }
  }

  onDestroy(() => void forget());

  const when = (time: number) => ago(time);
</script>

<div class="editor" data-testid="rebase-editor">
  {#if !opened}
    <EmptyState icon="commit" title="Interactive rebase" text="Choose “Interactive rebase…” on a branch or a commit." />
  {:else if loadError}
    <div class="pad">
      <Banner tone="warn" title="There is nothing to edit" data-testid="rebase-load-error">{loadError}</Banner>
      <Button variant="ghost" onclick={close}>Close</Button>
    </div>
  {:else if !todo}
    <div class="pad"><Skeleton lines={5} label="Reading the commits" /></div>
  {:else}
    <header class="head">
      <div>
        <h2 data-testid="rebase-title">Rebase {todo.branch} onto {opened.onto}</h2>
        <p class="note">
          Oldest commit first: they are replayed from the top down. Drag a row or press Alt+Up/Down to move it; P, R, E, S, F and D choose what happens to it.
        </p>
      </div>
      <Switch
        size="sm"
        label="Autosquash"
        description="Fold fixup! commits into the commit they name"
        data-testid="rebase-autosquash"
        bind:checked={autosquash}
      />
    </header>

    {#if guarded}
      <Banner tone="danger" title="This branch is protected" data-testid="rebase-protected">{guarded}</Banner>
    {/if}
    {#if error}
      <Banner tone="danger" data-testid="rebase-error">{error}</Banner>
    {/if}

    {#if sources.length > 0}
      <div class="suggest" data-testid="rebase-suggest">
        {#each sources as source (source.id)}
          <Button size="sm" loading={suggesting === source.id} onclick={() => suggest(source)} data-testid="rebase-suggest-{source.id}">
            Suggest: {source.title}
          </Button>
        {/each}
        {#if suggested}
          <Button size="sm" variant="ghost" onclick={reset} data-testid="rebase-reset">Reset</Button>
        {/if}
      </div>
      {#if suggestError}
        <Banner tone="warn" data-testid="rebase-suggest-error">{suggestError}</Banner>
      {/if}
      {#if suggestNotes.length > 0}
        <ul class="notes" data-testid="rebase-suggest-notes">
          {#each suggestNotes as n (n)}<li>{n}</li>{/each}
        </ul>
      {/if}
    {/if}

    <ol class="rows" bind:this={list} data-testid="rebase-rows" aria-label="Commits to replay, oldest first">
      {#each rows as row, i (commitOf(row))}
        <li
          class="row"
          class:dropped={row.kind === "drop"}
          class:dragging={dragFrom === i}
          class:before={hover?.index === i && !hover.after && dragFrom !== null}
          class:after={hover?.index === i && hover.after && dragFrom !== null}
          data-testid="rebase-row"
          data-commit={commitOf(row)}
          data-kind={row.kind}
          ondragover={(e) => onDragOver(e, i)}
          ondrop={(e) => onDrop(e, i)}
        >
          <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
          <div
            class="line"
            role="group"
            tabindex={focused === i ? 0 : -1}
            aria-label="{KIND_LABEL[row.kind]} {row.item.subject}"
            draggable="true"
            ondragstart={(e) => onDragStart(e, i)}
            ondragend={endDrag}
            onkeydown={(e) => onKey(e, i)}
            onfocus={() => (focused = i)}
          >
            <span class="grip" aria-hidden="true">⋮⋮</span>
            <Dropdown
              items={KINDS.map((k) => ({ id: k, label: KIND_LABEL[k], hint: KIND_HELP[k], run: () => pickKind(i, k) }))}
              menuLabel="What happens to this commit"
              size="sm"
            >
              {#snippet trigger(triggerProps)}
                <Button {...triggerProps} size="sm" variant="ghost" iconRight="chevron-down" data-testid="rebase-kind" data-kind={row.kind}>
                  {KIND_LABEL[row.kind]}
                </Button>
              {/snippet}
            </Dropdown>
            <code class="id">{commitOf(row).slice(0, 7)}</code>
            <span class="subject" data-testid="rebase-subject">{row.item.subject}</span>
            {#if row.item.published}
              <Badge value="published" tone="warn" title="This commit is on a remote" data-testid="rebase-published-badge" />
            {/if}
            {#if row.item.fixup_of}
              <span class="hint" data-testid="rebase-fixup-of">fixup of {row.item.fixup_of.slice(0, 7)}</span>
            {/if}
            <span class="meta">{row.item.author} · {when(row.item.time)}</span>
          </div>
          {#if takesMessage(row.kind)}
            <div class="message">
              <TextArea
                rows={3}
                value={row.message}
                label={row.kind === "reword" ? "New message" : "Message of the combined commit"}
                hint={row.kind === "squash" ? "Leave empty to join both messages." : "Leave empty to be asked when it gets there."}
                data-testid="rebase-message"
                oninput={(e) => edit(setMessage(rows, i, (e.currentTarget as HTMLTextAreaElement).value), i)}
              />
            </div>
          {/if}
        </li>
      {/each}
    </ol>

    <footer class="foot">
      <p class="summary" data-testid="rebase-summary">{summary(rows)}{touched ? "" : " (as they are)"}</p>
      {#if shared > 0}
        <Checkbox
          bind:checked={allowPublished}
          label="{shared === 1 ? '1 commit is' : `${shared} commits are`} already on a remote"
          description="I want to replace {shared === 1 ? 'it' : 'them'}; the branch needs a force push afterwards."
          data-testid="rebase-published"
        />
      {/if}
      {#if wrong}<p class="problem" data-testid="rebase-problem">{wrong}</p>{/if}
      <div class="buttons">
        <Button variant="ghost" onclick={close} data-testid="rebase-cancel">Cancel</Button>
        <Button icon="eye" loading={previewing} disabled={!!(wrong || guarded)} onclick={preview} data-testid="rebase-preview">Preview</Button>
        <Button variant="primary" loading={busy} disabled={!!blocked} onclick={start} data-testid="rebase-start">Start rebase</Button>
      </div>
    </footer>

    {#if dry}
      <section class="preview" data-testid="rebase-preview-view" aria-label="Preview">
        <h3 data-testid="rebase-preview-summary">{dry.summary}</h3>
        <p class="note">A preview: nothing in the repository has changed yet.</p>
        {#if dry.blocked}
          <Banner tone="warn" title="This cannot be done now">{dry.blocked.message}</Banner>
        {/if}
        {#if dry.conflicts?.length}
          <Banner tone="warn" title="It would stop with a conflict" data-testid="rebase-preview-conflicts">
            {dry.conflicts.join(", ")}. The rebase waits for you to resolve it; you can continue, skip the commit or abort.
          </Banner>
        {/if}
        <ul class="refs" data-testid="rebase-preview-refs">
          {#each dry.refs as r (r.name)}<li>{refLine(r)}</li>{/each}
          {#if dry.left_behind?.length}
            <li class="note">
              {dry.left_behind.length === 1 ? "1 commit is" : `${dry.left_behind.length} commits are`} no longer on a branch afterwards; the backup keeps them.
            </li>
          {/if}
        </ul>
        <div class="graph">
          {#key dry.id || dry.summary}
            <PreviewGraph {dry} select={dry.refs.find((r) => r.name === "HEAD")?.after ?? dry.graph.head ?? undefined} />
          {/key}
        </div>
        {#if dry.files.length > 0}
          <ul class="files" data-testid="rebase-preview-files">
            {#each dry.files as f (f.path)}<li><code>{f.path}</code> <span class="note">{f.change}</span></li>{/each}
          </ul>
        {:else}
          <p class="note">No files change; only the commits are rewritten.</p>
        {/if}
      </section>
    {/if}
  {/if}
</div>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3, 12px);
    height: 100%;
    min-height: 0;
    padding: var(--rt-space-3, 12px);
    box-sizing: border-box;
    overflow: auto;
  }
  .pad {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3, 12px);
    padding: var(--rt-space-3, 12px);
  }
  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--rt-space-3, 12px);
  }
  h2,
  h3 {
    margin: 0;
    font-size: var(--rt-font-size-lg, 15px);
  }
  h3 {
    font-size: var(--rt-font-size-md, 13px);
  }
  .note {
    margin: 4px 0 0;
    color: var(--rt-text-muted);
  }
  .suggest {
    display: flex;
    flex-wrap: wrap;
    gap: var(--rt-space-2, 8px);
  }
  .notes {
    margin: 0;
    padding-left: 1.2em;
    color: var(--rt-text-muted);
  }
  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md, 6px);
  }
  .row {
    border-bottom: 1px solid var(--rt-border);
    position: relative;
  }
  .row:last-child {
    border-bottom: 0;
  }
  .row.dragging {
    opacity: 0.5;
  }
  .row.before::before,
  .row.after::after {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    height: 2px;
    background: var(--rt-accent, var(--rt-border));
  }
  .row.before::before {
    top: -1px;
  }
  .row.after::after {
    bottom: -1px;
  }
  .line {
    display: flex;
    align-items: center;
    gap: var(--rt-space-2, 8px);
    padding: 4px 8px;
    cursor: grab;
    outline-offset: -2px;
  }
  .line:focus-visible {
    outline: 2px solid var(--rt-accent, currentColor);
  }
  .dropped .subject {
    text-decoration: line-through;
    color: var(--rt-text-muted);
  }
  .grip {
    color: var(--rt-text-muted);
    letter-spacing: -2px;
    user-select: none;
  }
  .id {
    font-family: var(--rt-font-mono, monospace);
    color: var(--rt-text-muted);
  }
  .subject {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hint,
  .meta {
    color: var(--rt-text-muted);
    font-size: var(--rt-font-size-sm, 12px);
    white-space: nowrap;
  }
  .message {
    padding: 0 8px 8px 40px;
  }
  .foot {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-2, 8px);
  }
  .summary {
    margin: 0;
    color: var(--rt-text-muted);
  }
  .problem {
    margin: 0;
    color: var(--rt-danger, inherit);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--rt-space-2, 8px);
  }
  .preview {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-2, 8px);
    padding-top: var(--rt-space-3, 12px);
    border-top: 1px solid var(--rt-border);
  }
  .refs,
  .files {
    margin: 0;
    padding: 0;
    list-style: none;
    font-family: var(--rt-font-mono, monospace);
    font-size: var(--rt-font-size-sm, 12px);
  }
  .graph {
    height: 320px;
    min-height: 0;
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md, 6px);
    overflow: hidden;
  }
</style>

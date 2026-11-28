<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The time machine (wave 2, strand A): operations and snapshots of the active repository in one
     timeline. The slider (oldest left, newest right) or the list picks a point; the preview names
     every ref that would move and every file that would change, with the commits around the
     refs and the line diff of a file; "Restore" makes it so, as an operation of its own (it can
     be taken back the same way). After a crash the interrupted operation is offered here too. -->
<script lang="ts">
  import { Banner, Button } from "@tailor-kit/ui";
  import { TimeAxis, type TimeMark } from "@tailor-kit/git-ui";
  import type { GitDiff } from "@tailor-kit/git-ui/types";

  import { BackendError } from "../commands/backend";
  import type { DryRun, RestorePoint, TimelineEntry } from "../commands/types";
  import { entryActor, entryDetail, entryKey, entryTitle, pointOf, shortRef, when } from "./model";
  import { boundDeps, recoveryOf, resolveRecovery } from "./state.svelte";

  let { repository }: { ctx?: unknown; repository?: string; props?: Record<string, unknown>; close?: () => void } =
    $props();

  const deps = boundDeps();
  const tm = deps.app.backend.timeMachine;
  const PAGE = 100;

  let entries = $state<TimelineEntry[]>([]);
  let more = $state(false);
  let selected = $state<string | null>(null);
  let before = $state(false);
  let plan = $state<DryRun | null>(null);
  let diffPath = $state<string | null>(null);
  let diff = $state<GitDiff | null>(null);
  let message = $state<{ tone: "ok" | "error"; text: string } | null>(null);
  let busy = $state(false);

  const describe = (e: unknown) => BackendError.from(e).message;
  const current = $derived(entries.find((e) => entryKey(e) === selected) ?? null);
  const point = $derived<RestorePoint | null>(current ? pointOf(current, before) : null);
  const recovery = $derived(repository ? recoveryOf(repository) : null);
  // The axis (wave 8, strand E, V6): a mark per entry, its height the number of files it changed.
  const marks = $derived<TimeMark[]>(
    entries.map((e) => ({
      id: entryKey(e),
      time: e.time,
      kind: e.kind,
      amount: e.kind === "snapshot" ? e.files.length : (e.files?.length ?? 0),
      label: entryTitle(e),
      muted: e.kind === "operation" && e.stale !== undefined,
    })),
  );
  let hover = $state<string | null>(null);
  const hovered = $derived(entries.find((e) => entryKey(e) === hover) ?? null);

  async function load(): Promise<void> {
    try {
      const page = await tm.timeline({ limit: PAGE });
      entries = page.entries;
      more = page.more;
      if (!entries.some((e) => entryKey(e) === selected)) selected = entries[0] ? entryKey(entries[0]) : null;
    } catch (e) {
      message = { tone: "error", text: describe(e) };
    }
  }

  async function loadMore(): Promise<void> {
    const last = entries.at(-1);
    if (!last) return;
    const page = await tm.timeline({ before: last.time, limit: PAGE });
    const known = new Set(entries.map(entryKey));
    entries = [...entries, ...page.entries.filter((e) => !known.has(entryKey(e)))];
    more = page.more;
  }

  $effect(() => {
    void deps.app.reloadCount;
    void load();
  });

  $effect(() => {
    const p = point;
    plan = null;
    diff = null;
    diffPath = null;
    if (!p) return;
    tm.restorePlan(p).then(
      (next) => {
        if (p === point) plan = next;
      },
      (e) => {
        if (p === point) message = { tone: "error", text: describe(e) };
      },
    );
  });

  async function showDiff(path: string): Promise<void> {
    if (!point) return;
    diffPath = path;
    diff = null;
    const p = point;
    try {
      const d = await tm.fileDiff(p, path);
      if (p === point && diffPath === path) diff = d;
    } catch (e) {
      message = { tone: "error", text: describe(e) };
    }
  }

  function pick(entry: TimelineEntry): void {
    selected = entryKey(entry);
    before = false;
  }

  function pickKey(key: string): void {
    const e = entries.find((x) => entryKey(x) === key);
    if (e) pick(e);
  }

  async function restore(): Promise<void> {
    if (!point) return;
    busy = true;
    message = null;
    try {
      const r = await tm.restore(point);
      message = { tone: "ok", text: r.message };
      selected = null;
      await deps.app.reload();
    } catch (e) {
      message = { tone: "error", text: describe(e) };
    } finally {
      busy = false;
    }
  }

  async function snapshotNow(): Promise<void> {
    busy = true;
    try {
      await tm.snapshot();
      message = { tone: "ok", text: "Snapshot taken." };
      selected = null;
      await load();
    } catch (e) {
      message = { tone: "error", text: describe(e) };
    } finally {
      busy = false;
    }
  }

  async function answer(choice: "back" | "keep"): Promise<void> {
    busy = true;
    try {
      message = { tone: "ok", text: await resolveRecovery(choice) };
    } catch (e) {
      message = { tone: "error", text: describe(e) };
    } finally {
      busy = false;
    }
  }
</script>

<div class="tm" data-testid="timeline">
  <header>
    <h2>Time machine</h2>
    <Button size="sm" icon="history" disabled={busy} onclick={snapshotNow}>Take a snapshot</Button>
  </header>

  {#if recovery}
    <div data-testid="recovery">
      <Banner tone="warn" title="An operation was interrupted">
        "{recovery.summary}" did not finish.
        {recovery.changed ? "The repository is between the state before and after it." : "Nothing had changed yet."}
        <div class="row">
          <Button size="sm" variant="primary" disabled={busy} onclick={() => answer("back")}>Go back to before</Button>
          <Button size="sm" disabled={busy} onclick={() => answer("keep")}>Keep as it is</Button>
        </div>
      </Banner>
    </div>
  {/if}

  {#if message}
    <p class={message.tone} role={message.tone === "error" ? "alert" : "status"}>{message.text}</p>
  {/if}

  {#if entries.length === 0}
    <p class="muted">No points yet. A snapshot is taken every few minutes while something changes, and before every action.</p>
  {:else}
    <div class="axis" data-testid="timeline-axis">
      <TimeAxis {marks} {selected} onselect={pickKey} onpreview={(id) => (hover = id)} />
      <p class="axis-read muted" data-testid="timeline-hover" aria-live="polite">
        {#if hovered}
          <strong>{entryTitle(hovered)}</strong> · {when(hovered.time)} · {entryDetail(hovered)}
        {:else if current}
          <strong>{entryTitle(current)}</strong> · {when(current.time)} · {entryDetail(current)}
        {/if}
      </p>
    </div>

    <div class="body">
      <ol class="list" aria-label="Timeline">
        {#each entries as entry (entryKey(entry))}
          <li>
            <button
              type="button"
              class:active={entryKey(entry) === selected}
              aria-current={entryKey(entry) === selected ? "true" : undefined}
              data-kind={entry.kind}
              onclick={() => pick(entry)}
            >
              <span class="title">{entryTitle(entry)}</span>
              <span class="muted">{when(entry.time)} · {entryDetail(entry)}</span>
              {#if entryActor(entry)}<span class="muted actor" data-testid="entry-actor">by {entryActor(entry)}</span>{/if}
            </button>
          </li>
        {/each}
        {#if more}
          <li><Button size="sm" variant="ghost" onclick={loadMore}>Older points</Button></li>
        {/if}
      </ol>

      <section class="preview" aria-label="Preview">
        {#if current?.kind === "operation"}
          <div class="row" role="radiogroup" aria-label="Which state">
            <label><input type="radio" name="side" checked={!before} onchange={() => (before = false)} /> After it</label>
            <label><input type="radio" name="side" checked={before} onchange={() => (before = true)} /> Before it</label>
          </div>
        {/if}
        {#if plan}
          <h3>{plan.summary}</h3>
          {#each plan.warnings ?? [] as w (w)}<p class="muted">{w}</p>{/each}
          {#if plan.refs.length > 0}
            <h4>Refs</h4>
            <ul class="refs" aria-label="Ref moves">
              {#each plan.refs as m (m.name)}
                <li>
                  <code>{shortRef(m.name)}</code>
                  {m.before ? m.before.slice(0, 7) : "new"} → {m.after ? m.after.slice(0, 7) : "removed"}
                </li>
              {/each}
            </ul>
          {/if}
          {#if plan.graph.commits.length > 0}
            <h4>Commits</h4>
            <ul class="graph" aria-label="Commits afterwards">
              {#each plan.graph.commits.slice(0, 12) as c (c.oid)}
                <li>
                  <code>{c.oid.slice(0, 7)}</code>
                  {c.summary}
                  {#each c.refs ?? [] as r (r)}<span class="label">{shortRef(r)}</span>{/each}
                </li>
              {/each}
            </ul>
          {/if}
          <h4>Files</h4>
          {#if plan.files.length === 0}
            <p class="muted">The files stay as they are.</p>
          {:else}
            <ul class="files" aria-label="Files">
              {#each plan.files as f (f.path)}
                <li>
                  <button type="button" class:active={diffPath === f.path} onclick={() => showDiff(f.path)}>
                    <span class="change">{f.change}</span>
                    {f.path}
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
          {#if diff}
            <div class="diff" data-testid="point-diff" aria-label={`Diff of ${diff.path}`}>
              {#if diff.binary}
                <p class="muted">Binary file.</p>
              {:else if diff.hunks.length === 0}
                <p class="muted">No change.</p>
              {:else}
                {#each diff.hunks as h, i (i)}
                  <pre>{#each h.lines as l, j (j)}<span class={l.kind}>{l.kind === "added" ? "+" : l.kind === "removed" ? "-" : " "}{l.text}
</span>{/each}</pre>
                {/each}
              {/if}
            </div>
          {/if}
          <div class="row">
            <Button variant="primary" disabled={busy || !point} onclick={restore}>Restore this point</Button>
            <span class="muted">You can take this back in the timeline.</span>
          </div>
        {:else if current}
          <p class="muted">Reading the point…</p>
        {/if}
      </section>
    </div>
  {/if}
</div>

<style>
  .tm {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-4);
    padding: var(--rt-space-5);
    min-height: 0;
    overflow: auto;
  }
  header,
  .row {
    display: flex;
    gap: var(--rt-space-3);
    align-items: center;
    flex-wrap: wrap;
  }
  header {
    justify-content: space-between;
  }
  h2 {
    font-size: 15px;
    margin: 0;
  }
  h3 {
    font-size: 14px;
    margin: 0;
  }
  h4 {
    font-size: var(--rt-text-small);
    color: var(--rt-fg-muted);
    margin: var(--rt-space-2) 0 0;
  }
  .axis {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-2);
  }
  .axis-read {
    min-height: 18px;
    margin: 0;
  }
  .body {
    display: grid;
    grid-template-columns: minmax(220px, 1fr) 2fr;
    gap: var(--rt-space-5);
    min-height: 0;
  }
  ol,
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-1);
  }
  .list button,
  .files button {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    width: 100%;
    text-align: left;
    font: inherit;
    color: var(--rt-fg);
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--rt-radius-md);
    padding: var(--rt-space-2) var(--rt-space-3);
    cursor: pointer;
  }
  .files button {
    flex-direction: row;
    gap: var(--rt-space-3);
  }
  .list button:hover,
  .files button:hover {
    background: var(--rt-bg-hover, rgba(127, 127, 127, 0.08));
  }
  button.active {
    border-color: var(--rt-border);
    background: var(--rt-bg-selected, rgba(127, 127, 127, 0.14));
  }
  .list button[data-kind="snapshot"] .title {
    color: var(--rt-fg-muted);
  }
  .preview {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
    min-width: 0;
  }
  .change {
    color: var(--rt-fg-muted);
    min-width: 64px;
  }
  .label {
    margin-left: var(--rt-space-2);
    padding: 0 var(--rt-space-2);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md);
    font-size: var(--rt-text-small);
  }
  .diff pre {
    margin: 0;
    padding: var(--rt-space-3);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md);
    overflow: auto;
    font-size: var(--rt-text-small);
  }
  .added {
    color: var(--rt-success, #2a7d2a);
  }
  .removed {
    color: var(--rt-danger);
  }
  .muted,
  .ok {
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
    margin: 0;
  }
  .error {
    color: var(--rt-danger);
    margin: 0;
  }
</style>

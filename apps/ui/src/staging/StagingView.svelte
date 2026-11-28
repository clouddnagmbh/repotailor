<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The staging view: one file's two sides, "Staged" (HEAD to index) and "Not staged" (index to
     working tree), each with its hunks and single changed lines. Choose with the mouse (click a line,
     or the box of a hunk) or the keyboard (arrows move, Space chooses); then stage, unstage or
     discard what is chosen. Discarding keeps a copy first and offers "Restore". -->
<script lang="ts">
  import { untrack } from "svelte";

  import type { GitIndexDiff, GitPatchSide, GitWorkingFile } from "@tailor-kit/git-ui/types";

  import { restoreDiscardOf } from "./api";
  import {
    chosenCount,
    hunkState,
    lineKey,
    moveCursor,
    toPatch,
    toggleHunk,
    toggleLine,
  } from "./model";
  import { reloadApp, stagingGit } from "./state.svelte";

  let { props, close }: { ctx?: unknown; repository?: string; props: Record<string, unknown>; close: () => void } = $props();

  type Pane = { diff: GitIndexDiff | null; chosen: Set<string>; cursor: { hunk: number; line: number } | null };
  const blank = (): Pane => ({ diff: null, chosen: new Set(), cursor: null });

  let files = $state<GitWorkingFile[]>([]);
  let path = $state<string | null>(untrack(() => (typeof props.path === "string" ? props.path : null)));
  let staged = $state<Pane>(blank());
  let unstaged = $state<Pane>(blank());
  let message = $state<{ tone: "ok" | "error"; text: string; restore?: string } | null>(null);
  let busy = $state(false);

  const git = stagingGit();
  const restore = restoreDiscardOf(git);

  async function load(): Promise<void> {
    files = (await git.workingCopy()).files;
    path ??= files[0]?.path ?? null;
    staged = blank();
    unstaged = blank();
    if (!path) return;
    try {
      const [s, u] = await Promise.all([git.indexDiff(path, "staged"), git.indexDiff(path, "unstaged")]);
      staged.diff = s;
      unstaged.diff = u;
    } catch (e) {
      message = { tone: "error", text: describe(e) };
    }
  }

  function describe(e: unknown): string {
    return e instanceof Error ? e.message : String(e);
  }

  $effect(() => {
    void load();
  });

  const pane = (side: GitPatchSide) => (side === "staged" ? staged : unstaged);

  async function run(work: () => Promise<void>, done?: string, restoreFor?: string): Promise<void> {
    busy = true;
    message = null;
    try {
      await work();
      if (done) message = { tone: "ok", text: done, restore: restoreFor };
    } catch (e) {
      message = { tone: "error", text: describe(e) };
    }
    busy = false;
    const keep = message;
    await load();
    message = keep;
    await reloadApp();
  }

  function apply(side: GitPatchSide, action: "stage" | "unstage" | "discard"): Promise<void> {
    const p = pane(side);
    if (!p.diff) return Promise.resolve();
    const n = chosenCount(p.diff.diff, p.chosen);
    if (n === 0) return Promise.resolve();
    const patch = toPatch(p.diff, p.chosen);
    const lines = `${n} ${n === 1 ? "line" : "lines"}`;
    if (action === "stage") return run(() => git.stagePatch(patch), `Staged ${lines}.`);
    if (action === "unstage") return run(() => git.unstagePatch(patch), `Unstaged ${lines}.`);
    return run(() => git.discardPatch(patch), `Discarded ${lines}. A copy of the file was kept.`, patch.path);
  }

  function restoreNow(target: string): Promise<void> {
    return run(() => restore!(target), "Restored the discarded lines.");
  }

  const wholeFile = (action: "stage" | "unstage") => {
    const target = path;
    return target ? run(() => (action === "stage" ? git.stage([target]) : git.unstage([target])), action === "stage" ? "Staged the file." : "Unstaged the file.") : Promise.resolve();
  };

  function keydown(side: GitPatchSide, e: KeyboardEvent): void {
    const p = pane(side);
    if (!p.diff) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      p.cursor = moveCursor(p.diff.diff, p.cursor, e.key === "ArrowDown" ? 1 : -1);
    } else if (e.key === " " && p.cursor) {
      e.preventDefault();
      p.chosen = toggleLine(p.chosen, p.cursor.hunk, p.cursor.line);
    } else if (e.key === "Enter" && p.chosen.size > 0) {
      e.preventDefault();
      void apply(side, side === "staged" ? "unstage" : "stage");
    }
  }

  function clickLine(side: GitPatchSide, hunk: number, line: number): void {
    const p = pane(side);
    p.cursor = { hunk, line };
    p.chosen = toggleLine(p.chosen, hunk, line);
  }

  const sides: { side: GitPatchSide; title: string }[] = [
    { side: "staged", title: "Staged" },
    { side: "unstaged", title: "Not staged" },
  ];
</script>

<div class="view" data-testid="staging-view">
  <aside class="list" aria-label="Changed files">
    {#each files as f (f.path)}
      <button class="file" class:on={f.path === path} data-testid="staging-view-file" data-path={f.path} onclick={() => { path = f.path; message = null; void load(); }}>{f.path}</button>
    {:else}
      <p class="muted">No changes.</p>
    {/each}
  </aside>

  <section class="panes">
    {#if message}
      <div class="message" class:error={message.tone === "error"} role={message.tone === "error" ? "alert" : "status"} data-testid="staging-message">
        <span>{message.text}</span>
        {#if message.restore && restore}
          {@const target = message.restore}
          <button data-testid="staging-restore" onclick={() => restoreNow(target)}>Restore</button>
        {/if}
      </div>
    {/if}
    {#if !path}
      <p class="muted">Choose a changed file.</p>
    {:else}
      <h3 class="path" data-testid="staging-path">{path}</h3>
      <div class="two">
        {#each sides as { side, title } (side)}
          {@const p = pane(side)}
          <div class="pane" data-testid="staging-pane" data-side={side}>
            <header>
              <h4>{title}</h4>
              <span class="actions">
                {#if side === "unstaged"}
                  <button data-testid="staging-stage" disabled={busy || !p.diff || p.chosen.size === 0} onclick={() => apply("unstaged", "stage")}>Stage selected</button>
                  <button data-testid="staging-discard" disabled={busy || !p.diff || p.chosen.size === 0} onclick={() => apply("unstaged", "discard")}>Discard selected</button>
                  <button data-testid="staging-stage-file" disabled={busy || !p.diff || (!p.diff.diff.binary && p.diff.diff.hunks.length === 0)} onclick={() => wholeFile("stage")}>Stage file</button>
                {:else}
                  <button data-testid="staging-unstage" disabled={busy || !p.diff || p.chosen.size === 0} onclick={() => apply("staged", "unstage")}>Unstage selected</button>
                  <button data-testid="staging-unstage-file" disabled={busy || !p.diff || (!p.diff.diff.binary && p.diff.diff.hunks.length === 0)} onclick={() => wholeFile("unstage")}>Unstage file</button>
                {/if}
              </span>
            </header>
            <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
            <div class="diff" role="listbox" aria-multiselectable="true" aria-label="{title} changes of {path}" tabindex="0" onkeydown={(e) => keydown(side, e)}>
              {#if !p.diff}
                <p class="muted">Reading…</p>
              {:else if p.diff.diff.binary}
                <p class="muted" data-testid="staging-binary">This is not a text file: stage or unstage it as a whole.</p>
              {:else if p.diff.diff.hunks.length === 0}
                <p class="muted" data-testid="staging-empty">Nothing here.</p>
              {:else}
                {#each p.diff.diff.hunks as hunk, h (h)}
                  {@const hs = hunkState(p.diff.diff, p.chosen, h)}
                  <div class="hunk" data-testid="staging-hunk" data-hunk={h}>
                    <label class="hunk-head">
                      <input
                        type="checkbox"
                        tabindex="-1"
                        data-testid="staging-hunk-check"
                        aria-label="Choose all changes of hunk {h + 1}"
                        checked={hs === "all"}
                        indeterminate={hs === "some"}
                        onchange={() => (p.chosen = toggleHunk(p.diff!.diff, p.chosen, h))}
                      />
                      <code>@@ -{hunk.old_start},{hunk.old_lines} +{hunk.new_start},{hunk.new_lines} @@</code>
                    </label>
                    {#each hunk.lines as line, i (i)}
                      {#if line.kind === "context"}
                        <div class="line context"><span class="mark"></span><code>{line.text}</code></div>
                      {:else}
                        {@const on = p.chosen.has(lineKey(h, i))}
                        <!-- svelte-ignore a11y_click_events_have_key_events -->
                        <div
                          class="line {line.kind}"
                          class:on
                          class:cursor={p.cursor?.hunk === h && p.cursor?.line === i}
                          role="option"
                          tabindex="-1"
                          aria-selected={on}
                          data-testid="staging-line"
                          data-hunk={h}
                          data-line={i}
                          data-kind={line.kind}
                          data-chosen={on}
                          onclick={() => clickLine(side, h, i)}
                        >
                          <span class="mark">{line.kind === "added" ? "+" : "-"}</span><code>{line.text}</code>
                        </div>
                      {/if}
                    {/each}
                  </div>
                {/each}
              {/if}
            </div>
          </div>
        {/each}
      </div>
    {/if}
    <footer><button onclick={close}>Close</button></footer>
  </section>
</div>

<style>
  .view {
    display: grid;
    grid-template-columns: minmax(140px, 220px) 1fr;
    height: 100%;
    min-height: 0;
    background: var(--rt-bg);
    color: var(--rt-fg);
  }
  .list {
    border-right: 1px solid var(--rt-border);
    overflow: auto;
    display: flex;
    flex-direction: column;
    padding: var(--rt-space-3);
    gap: 2px;
  }
  .file {
    text-align: left;
    background: none;
    border: 0;
    border-radius: var(--rt-radius-sm);
    padding: 3px var(--rt-space-3);
    color: var(--rt-fg);
    cursor: pointer;
    font-size: var(--rt-text-small);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .file.on {
    background: var(--rt-bg-selected);
  }
  .panes {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    padding: var(--rt-space-4);
    gap: var(--rt-space-3);
  }
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--rt-space-4);
    flex: 1;
    min-height: 0;
  }
  .pane {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md);
  }
  .pane header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: var(--rt-space-2) var(--rt-space-3);
    border-bottom: 1px solid var(--rt-border);
    gap: var(--rt-space-3);
    flex-wrap: wrap;
  }
  h3,
  h4 {
    margin: 0;
    font-size: var(--rt-text-body);
  }
  .actions {
    display: flex;
    gap: var(--rt-space-2);
    flex-wrap: wrap;
  }
  .diff {
    flex: 1;
    overflow: auto;
    font-family: var(--rt-font-mono);
    font-size: var(--rt-text-small);
    outline: none;
  }
  .diff:focus-visible {
    box-shadow: inset 0 0 0 var(--rt-focus-width, 2px) var(--rt-focus, var(--rt-accent));
  }
  .hunk-head {
    display: flex;
    gap: var(--rt-space-3);
    align-items: center;
    padding: 2px var(--rt-space-3);
    background: var(--rt-surface-2);
    color: var(--rt-fg-muted);
  }
  .line {
    display: flex;
    gap: var(--rt-space-3);
    padding: 0 var(--rt-space-3);
    white-space: pre;
  }
  .line.added {
    background: var(--rt-diff-add-bg);
    cursor: pointer;
  }
  .line.removed {
    background: var(--rt-diff-del-bg);
    cursor: pointer;
  }
  .line.on {
    box-shadow: inset 3px 0 0 var(--rt-accent);
    font-weight: var(--rt-weight-semibold);
  }
  .line.cursor {
    outline: 1px dashed var(--rt-border-focus);
    outline-offset: -1px;
  }
  .mark {
    width: 1ch;
    flex: none;
    color: var(--rt-fg-muted);
  }
  .message {
    display: flex;
    gap: var(--rt-space-3);
    align-items: center;
    padding: var(--rt-space-2) var(--rt-space-3);
    border-radius: var(--rt-radius-md);
    background: var(--rt-ok-bg);
    color: var(--rt-ok-fg);
    font-size: var(--rt-text-small);
  }
  .message.error {
    background: var(--rt-danger-bg);
    color: var(--rt-danger-fg);
  }
  .muted {
    color: var(--rt-fg-muted);
    padding: var(--rt-space-3);
    margin: 0;
  }
  footer {
    display: flex;
    justify-content: flex-end;
  }
</style>

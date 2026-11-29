<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The diff of the file shown in the changes view, inline (no modal): hunks with a box each and a
     box per changed line. Unticking a line leaves it out of the commit (the file shows ◐ in the
     list); nothing is staged until the commit. A file with something in the index shows that part
     first, read-only. Conflicts, binary files and files that cannot be chosen line by line show
     what they are. -->
<script lang="ts">
  import { ChangeBar } from "@tailor-kit/git-ui";
  import type { GitDiff } from "@tailor-kit/git-ui/types";
  import { Banner, Button, EmptyState, Skeleton } from "@tailor-kit/ui";
  import { getGitViews } from "@tailor-kit/git-ui";
  import FileEditorSwitch from "@tailor-kit/git-ui/extension/FileEditorSwitch.svelte";

  import { lineKey } from "../staging/model";
  import { openStagingView } from "../staging/state.svelte";
  import type { ChangesState } from "./changes.svelte";
  import { lineChoosable, split } from "./model";

  let { state: s }: { state: ChangesState } = $props();

  const views = getGitViews();
  const file = $derived(s.current);
  const unstaged = $derived(s.diff.unstaged?.diff ?? null);
  const staged = $derived(s.diff.staged?.diff ?? null);
  const pick = $derived(file !== null && lineChoosable(file) && unstaged !== null);
  const ticked = $derived(s.ticked);
  const counts = $derived(file ? s.counts[file.path] : undefined);

  /** From this many lines the diff is not drawn line by line (a 10 MB file): the kit's virtualised diff shows it. */
  const LARGE_LINES = 2000;
  const large = $derived(unstaged !== null && unstaged.hunks.reduce((n, h) => n + h.lines.length, 0) > LARGE_LINES);

  const SIGN = { context: " ", added: "+", removed: "-" } as const;

  /** Added and removed lines of a hunk that are ticked, and how many there are. */
  function hunkTicks(diff: GitDiff, hunk: number): { on: number; all: number } {
    let on = 0;
    let all = 0;
    diff.hunks[hunk]!.lines.forEach((l, i) => {
      if (l.kind === "context") return;
      all++;
      if (ticked.has(lineKey(hunk, i))) on++;
    });
    return { on, all };
  }

  function oldNo(diff: GitDiff, hunk: number, line: number): string {
    const h = diff.hunks[hunk]!;
    let n = h.old_start;
    for (let i = 0; i < line; i++) if (h.lines[i]!.kind !== "added") n++;
    return h.lines[line]!.kind === "added" ? "" : String(n);
  }
  function newNo(diff: GitDiff, hunk: number, line: number): string {
    const h = diff.hunks[hunk]!;
    let n = h.new_start;
    for (let i = 0; i < line; i++) if (h.lines[i]!.kind !== "removed") n++;
    return h.lines[line]!.kind === "removed" ? "" : String(n);
  }

  const head = (h: GitDiff["hunks"][number]) => `@@ -${h.old_start},${h.old_lines} +${h.new_start},${h.new_lines} @@`;
</script>

<section class="diff" data-testid="inline-diff" aria-label={file ? `Changes in ${file.path}` : "Changes"}>
  {#if !file}
    <EmptyState icon="compare" title="Pick a file" text="Its changes show here. Use the arrow keys to walk through the files." size="sm" />
  {:else}
    <header>
      <span class="path" data-testid="changes-path" title={file.path}>
        <span class="dir">{split(file.path).dir ? `${split(file.path).dir}/` : ""}</span><strong>{split(file.path).name}</strong>
      </span>
      {#if counts}
        <span class="counts"><span class="add">+{counts.added}</span> <span class="del">−{counts.removed}</span> <ChangeBar added={counts.added} removed={counts.removed} label={false} /></span>
      {/if}
      <span class="grow"></span>
      {#if file.state !== "conflicted" && file.state !== "deleted"}
        <Button size="sm" variant="ghost" icon="stage" data-testid="changes-stage-lines" onclick={() => openStagingView(file.path)}>Stage lines…</Button>
      {/if}
      <Button size="sm" variant="ghost" icon="file-text" data-testid="changes-open" onclick={() => views.open({ kind: "file", path: file.path })}>Open file</Button>
    </header>

    {#if file.state === "conflicted"}
      <div class="note">
        <Banner tone="danger" title="This file has a conflict">
          Both sides changed the same lines. Resolve it before you commit.
          <Button size="sm" variant="primary" icon="merge" data-testid="changes-resolve" onclick={() => views.open({ kind: "merge" })}>Resolve conflicts</Button>
        </Banner>
      </div>
    {:else if s.diff.loading && !unstaged && !staged}
      <div class="pad"><Skeleton lines={4} label="Reading the changes" /></div>
    {:else if s.diff.error}
      <div class="note"><Banner tone="danger">{s.diff.error}</Banner></div>
    {:else}
      <!-- An extension's diff editor for this file (the plugin's "Structure", an add-on's) can be
           chosen above the diff, as in the kit's views; the own diff stays the default. -->
      <FileEditorSwitch path={file.path} from="HEAD" to={null}>
      {#if staged}
        <div class="block" data-testid="diff-staged">
          <h3>Staged <span class="muted">in the index; goes into the commit</span></h3>
          {#if staged.binary}
            <p class="muted pad">Binary file.</p>
          {:else}
            {#each staged.hunks as h, hi (hi)}
              <div class="hunk">
                <div class="hunk-head"><code>{head(h)}</code></div>
                {#each h.lines as l, li (li)}
                  <div class="line {l.kind}">
                    <span class="no">{oldNo(staged, hi, li)}</span><span class="no">{newNo(staged, hi, li)}</span>
                    <span class="sign">{SIGN[l.kind]}</span><span class="text">{l.text}</span>
                  </div>
                {/each}
              </div>
            {/each}
          {/if}
        </div>
      {/if}
      {#if unstaged}
        {#if unstaged.binary}
          <p class="muted pad" data-testid="diff-binary">Binary file: it goes into the commit as a whole.</p>
        {:else if unstaged.hunks.length === 0}
          <p class="muted pad">{staged ? "Nothing else changed." : "No line changes."}</p>
        {:else if large}
          <div class="note" data-testid="diff-large">
            <Banner tone="info" title="A large diff">
              It is too long to choose line by line; the whole file goes into the commit.
              <Button size="sm" icon="compare" data-testid="diff-large-open" onclick={() => views.open({ kind: "changes" })}>Show it in the large-diff view</Button>
            </Banner>
          </div>
        {:else}
          <div class="block" data-testid="diff-unstaged">
            {#if staged}<h3>Not staged</h3>{/if}
            {#each unstaged.hunks as h, hi (hi)}
              {@const t = hunkTicks(unstaged, hi)}
              <div class="hunk" data-testid="diff-hunk">
                <div class="hunk-head">
                  {#if pick}
                    <input
                      type="checkbox"
                      data-testid="diff-hunk-check"
                      aria-label="Include hunk {hi + 1} ({t.all} changed lines)"
                      checked={t.on === t.all}
                      indeterminate={t.on > 0 && t.on < t.all}
                      onchange={() => s.tickHunk(hi)}
                    />
                  {/if}
                  <code>{head(h)}</code>
                  {#if pick}<span class="muted">{t.on} of {t.all} lines</span>{/if}
                </div>
                {#each h.lines as l, li (li)}
                  <div class="line {l.kind}" class:off={pick && l.kind !== "context" && !ticked.has(lineKey(hi, li))} data-testid="diff-line" data-kind={l.kind}>
                    <span class="box">
                      {#if pick && l.kind !== "context"}
                        <input
                          type="checkbox"
                          data-testid="diff-line-check"
                          aria-label="Include {l.kind === 'added' ? 'added' : 'removed'} line {l.kind === 'added' ? newNo(unstaged, hi, li) : oldNo(unstaged, hi, li)}"
                          checked={ticked.has(lineKey(hi, li))}
                          onchange={() => s.tickLine(hi, li)}
                        />
                      {/if}
                    </span>
                    <span class="no">{oldNo(unstaged, hi, li)}</span><span class="no">{newNo(unstaged, hi, li)}</span>
                    <span class="sign">{SIGN[l.kind]}</span><span class="text">{l.text}</span>
                  </div>
                {/each}
              </div>
            {/each}
          </div>
        {/if}
      {/if}
      {#if !staged && !unstaged}
        <p class="muted pad">There is no diff to show for this file.</p>
      {/if}
      </FileEditorSwitch>
    {/if}
  {/if}
</section>

<style>
  .diff {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    flex: 1;
    overflow: auto;
  }
  header {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: var(--rt-space-4);
    padding: var(--rt-space-3) var(--rt-space-5);
    border-bottom: 1px solid var(--rt-border);
    background: var(--rt-surface-1);
  }
  .path {
    min-width: 0;
    font-family: var(--rt-font-mono);
    font-size: var(--rt-text-small);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dir {
    color: var(--rt-fg-muted);
  }
  .grow {
    flex: 1;
  }
  .counts {
    display: inline-flex;
    align-items: center;
    gap: var(--rt-space-3);
    font: var(--rt-font-small);
    font-variant-numeric: tabular-nums;
  }
  .add {
    color: var(--rt-ok-fg);
  }
  .del {
    color: var(--rt-danger-fg);
  }
  .note,
  .pad {
    padding: var(--rt-space-5);
  }
  .muted {
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
  }
  .block h3 {
    margin: 0;
    padding: var(--rt-space-3) var(--rt-space-5);
    font: var(--rt-font-caption);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--rt-fg-muted);
    background: var(--rt-surface-sunken);
  }
  .hunk {
    content-visibility: auto;
    contain-intrinsic-size: auto 120px;
  }
  .hunk-head {
    display: flex;
    align-items: center;
    gap: var(--rt-space-4);
    padding: var(--rt-space-2) var(--rt-space-5);
    background: var(--rt-surface-sunken);
    border-top: 1px solid var(--rt-border);
    color: var(--rt-fg-muted);
    font-family: var(--rt-font-mono);
    font-size: var(--rt-text-small);
  }
  .line {
    display: grid;
    grid-template-columns: 28px 44px 44px 16px minmax(0, 1fr);
    align-items: baseline;
    font-family: var(--rt-font-mono);
    font-size: var(--rt-text-small);
    line-height: 20px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .block:has(.hunk-head) .line {
    grid-template-columns: 28px 44px 44px 16px minmax(0, 1fr);
  }
  .line.added {
    background: var(--rt-diff-add-bg);
  }
  .line.removed {
    background: var(--rt-diff-del-bg);
  }
  .line.off {
    opacity: 0.45;
  }
  .no {
    color: var(--rt-fg-muted);
    text-align: right;
    padding-right: var(--rt-space-3);
    user-select: none;
  }
  .sign {
    color: var(--rt-fg-muted);
    user-select: none;
  }
  .box {
    display: flex;
    justify-content: center;
  }
  [data-testid="diff-staged"] .line {
    grid-template-columns: 44px 44px 16px minmax(0, 1fr);
  }
</style>

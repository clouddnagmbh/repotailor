<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The changed files, grouped Conflicts / Staged / Changes. Each row has a box (all, some of the
     lines ◐, none), the name with its folder, a +/- bar and, on hover or focus, the actions
     "Discard", "Stage" and "Open". The arrow keys walk the list, Space ticks the file. -->
<script lang="ts">
  import { ChangeBar, ExtensionActions, extensionGitActions, getGitExtensions, getGitHost, getGitViews, vimKeys, type VimList } from "@tailor-kit/git-ui";
  import type { GitWorkingFile } from "@tailor-kit/git-ui/types";
  import { Badge, Checkbox, IconButton } from "@tailor-kit/ui";
  import { tick as afterRender } from "svelte";

  import type { ChangesState } from "./changes.svelte";
  import { groups, split } from "./model";

  let { state: s }: { state: ChangesState } = $props();

  const views = getGitViews();
  const host = getGitHost();
  const extensions = getGitExtensions();
  // What add-ons offer for these changes (the files that are ticked).
  const extra = $derived(
    extensionGitActions(extensions, { kind: "changes", repository: s.app.activeTab?.id ?? "", paths: s.paths.map((p) => `/${p}`) }),
  );
  const grouped = $derived(groups(s.files));
  const total = $derived(grouped.reduce((n, g) => n + g.files.length, 0));
  const ticked = $derived(grouped.flatMap((g) => g.files).filter((f) => s.tick(f) !== "none").length);

  const LETTER = { added: "A", modified: "M", deleted: "D", renamed: "R" } as const;
  const TONE = { A: "ok", M: "warn", D: "danger", R: "info", U: "danger", "?": "neutral" } as const;

  function letter(f: GitWorkingFile): keyof typeof TONE {
    if (f.state === "conflicted") return "U";
    if (f.from) return "R";
    if (f.state === "deleted") return "D";
    if (f.state === "modified") return "M";
    return f.staged ? LETTER[f.staged].charAt(0) as "A" : "?";
  }

  async function focusRow(path: string | null): Promise<void> {
    await afterRender();
    if (path) document.querySelector<HTMLElement>(`[data-testid="changes-row"][data-path="${CSS.escape(path)}"]`)?.focus();
  }

  function onkeydown(e: KeyboardEvent): void {
    const t = e.target as HTMLElement | null;
    if (t?.closest("input, textarea, select, [role='menu']") || e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      s.move(e.key === "ArrowDown" ? 1 : -1);
      void focusRow(s.selected);
    } else if (e.key === " " && s.current) {
      e.preventDefault();
      s.toggle(s.current);
    }
  }

  // Vim keys (off unless switched on in the settings): j/k/gg/G/Ctrl+d walk the list, / finds.
  const vimList: VimList = {
    count: () => s.ordered.length,
    index: () => s.ordered.findIndex((f) => f.path === s.selected),
    select: (i) => {
      const f = s.ordered[i];
      if (f) s.select(f.path);
    },
    labels: () => s.ordered.map((f) => f.path),
    activate: () => {
      if (s.current) views.open({ kind: "file", path: s.current.path });
    },
  };

  function allToggle(on: boolean): void {
    for (const g of grouped) for (const f of g.files) if (f.state !== "conflicted") s.tickFile(f, on);
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="list" aria-label="Changed files" data-testid="changes-list" use:vimKeys={() => (host.keyboard?.vim ? vimList : null)} {onkeydown}>
  <header>
    <Checkbox
      aria-label="All files"
      data-testid="changes-all"
      checked={ticked === total && total > 0}
      indeterminate={ticked > 0 && ticked < total}
      onchange={(e: Event) => allToggle((e.currentTarget as HTMLInputElement).checked)}
    />
    <span class="count" data-testid="changes-count">{total} {total === 1 ? "file" : "files"}</span>
    <span class="grow"></span>
    {#if extra.length > 0}<ExtensionActions actions={extra} label="Changes actions" size="sm" variant="ghost" />{/if}
    <IconButton icon="stash" size="sm" label="Park changes" tooltipPlacement="bottom" data-testid="changes-park" disabled={total === 0 || s.conflicted.length > 0 || s.busy !== null} onclick={() => void s.park()} />
  </header>

  <div class="scroll" role="listbox" aria-label="Changed files">
    {#each grouped as g (g.group)}
      <h3 data-testid="changes-group" data-group={g.group}>{g.title} <span class="n">{g.files.length}</span></h3>
      <ul>
        {#each g.files as f (f.path)}
          {@const tick = s.tick(f)}
          {@const parts = split(f.path)}
          {@const c = s.counts[f.path]}
          <li class="row" class:selected={f.path === s.selected} data-testid="git-file" data-path={f.path} data-tick={tick} data-state={f.state}>
            <Checkbox
              data-testid="git-file-check"
              aria-label="Include {parts.name}"
              disabled={f.state === "conflicted"}
              checked={tick === "all"}
              indeterminate={tick === "some"}
              onchange={(e: Event) => s.tickFile(f, (e.currentTarget as HTMLInputElement).checked)}
            />
            <button
              type="button"
              class="main"
              role="option"
              aria-selected={f.path === s.selected}
              data-testid="changes-row"
              data-path={f.path}
              data-state={f.state}
              aria-current={f.path === s.selected ? "true" : undefined}
              tabindex={f.path === s.selected || (s.selected === null && f === grouped[0]?.files[0]) ? 0 : -1}
              title={f.path}
              onclick={() => s.select(f.path)}
            >
              <Badge kind="status" value={letter(f)} tone={TONE[letter(f)]} />
              <span class="name">{parts.name}</span>
              {#if parts.dir}<span class="dir">{parts.dir}</span>{/if}
              {#if f.from}<span class="dir" data-testid="changes-from">← {f.from.replace(/^\//, "")}</span>{/if}
            </button>
            {#if tick === "some"}<span class="partial" data-testid="git-file-partial" title="Some lines are left out">◐</span>{/if}
            {#if c}<span class="bar"><ChangeBar added={c.added} removed={c.removed} /></span>{/if}
            <span class="hover">
              {#if f.state !== "conflicted"}
                <IconButton icon="undo" size="sm" label="Discard changes in {parts.name}" tooltipPlacement="left" data-testid="changes-discard" disabled={s.busy !== null} onclick={() => void s.discard(f)} />
                <IconButton
                  icon={f.staged !== undefined && !f.unstaged ? "minus" : "add"}
                  size="sm"
                  label={f.staged !== undefined && !f.unstaged ? `Unstage ${parts.name}` : `Stage ${parts.name}`}
                  tooltipPlacement="left"
                  data-testid="changes-stage"
                  disabled={s.busy !== null}
                  onclick={() => void s.stage(f, !(f.staged !== undefined && !f.unstaged))}
                />
              {/if}
              <IconButton icon="file-text" size="sm" label="Open {parts.name}" tooltipPlacement="left" data-testid="changes-row-open" onclick={() => views.open({ kind: "file", path: f.path })} />
            </span>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="clean" data-testid="git-clean">No changes. Everything is committed.</p>
    {/each}
  </div>
</section>

<style>
  .list {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    flex: 1;
  }
  header {
    display: flex;
    align-items: center;
    gap: var(--rt-space-4);
    padding: var(--rt-space-3) var(--rt-space-5);
    border-bottom: 1px solid var(--rt-border);
  }
  .grow {
    flex: 1;
  }
  .count {
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
  }
  .scroll {
    overflow: auto;
    flex: 1;
    min-height: 0;
  }
  h3 {
    margin: 0;
    padding: var(--rt-space-4) var(--rt-space-5) var(--rt-space-2);
    font: var(--rt-font-caption);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--rt-fg-muted);
  }
  .n {
    font-variant-numeric: tabular-nums;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .row {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--rt-space-3);
    padding: 0 var(--rt-space-4) 0 var(--rt-space-5);
    min-height: 28px;
  }
  .row:hover {
    background: var(--rt-surface-sunken);
  }
  .row.selected {
    background: var(--rt-accent-subtle);
  }
  .main {
    display: flex;
    align-items: center;
    gap: var(--rt-space-3);
    flex: 1;
    min-width: 0;
    padding: var(--rt-space-2) 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .main:focus-visible {
    outline: none;
    box-shadow: var(--rt-focus-ring);
    border-radius: var(--rt-radius-sm);
  }
  .name {
    white-space: nowrap;
  }
  .dir {
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .partial {
    color: var(--rt-warn-fg);
  }
  .bar {
    flex: none;
  }
  .hover {
    position: absolute;
    right: var(--rt-space-4);
    top: 50%;
    transform: translateY(-50%);
    display: inline-flex;
    gap: var(--rt-space-1);
    padding-left: var(--rt-space-3);
    background: var(--rt-surface-sunken);
    border-radius: var(--rt-radius-md);
    opacity: 0;
    pointer-events: none;
  }
  .row.selected .hover {
    background: var(--rt-accent-subtle);
  }
  .row:hover .hover,
  .row:focus-within .hover {
    opacity: 1;
    pointer-events: auto;
  }
  .clean {
    margin: 0;
    padding: var(--rt-space-6) var(--rt-space-5);
    color: var(--rt-fg-muted);
  }
</style>

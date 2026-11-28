<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The branch switcher (⌘B): local and remote branches and tags in one list, filtered as you type.
     ↑↓ choose, ↩ switches (a remote branch becomes a tracking branch in the same step), ⌘↩ opens
     the branch in a worktree, ⌥↩ opens the menu of the row, ⇥ changes where a new branch starts,
     Esc closes. The one-line plan under the list says what ↩ will do (parking included). -->
<script lang="ts">
  import { Icon, Kbd, isMacPlatform } from "@tailor-kit/ui";
  import { tick } from "svelte";

  import { ageText, highlight, type SwitcherRow } from "./model";
  import type { BranchSwitcher } from "./controller.svelte";

  let { ctl }: { ctl: BranchSwitcher } = $props();

  const mac = isMacPlatform();
  let listEl = $state<HTMLElement>();
  let returnFocus: HTMLElement | null = null;

  $effect.pre(() => {
    if (ctl.open) returnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  });

  async function restoreFocus(done = true) {
    if (!done) return;
    await tick();
    if (returnFocus?.isConnected) returnFocus.focus();
    returnFocus = null;
  }

  async function close() {
    ctl.close();
    await restoreFocus();
  }

  function onkeydown(e: KeyboardEvent) {
    const mod = mac ? e.metaKey : e.ctrlKey;
    if (ctl.menu) {
      if (e.key === "ArrowDown") ctl.moveMenu(1);
      else if (e.key === "ArrowUp") ctl.moveMenu(-1);
      else if (e.key === "Enter" && e.altKey) ctl.closeMenu();
      else if (e.key === "Enter") void ctl.runMenu();
      else if (e.key === "Escape") ctl.closeMenu();
      else if (e.key !== "Tab") return;
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    if (e.key === "ArrowDown") ctl.move(1);
    else if (e.key === "ArrowUp") ctl.move(-1);
    else if (e.key === "Enter" && e.altKey) ctl.openMenu();
    else if (e.key === "Enter" && mod) void ctl.chooseInWorktree().then(restoreFocus);
    else if (e.key === "Enter") void ctl.choose().then(restoreFocus);
    else if (e.key === "Tab") ctl.nextStart();
    else if (e.key === "Escape") void close();
    else return;
    e.preventDefault();
    e.stopPropagation();
    void tick().then(() => listEl?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" }));
  }

  const autofocus = (el: HTMLInputElement) => {
    el.focus();
  };

  const icon = (r: SwitcherRow) => (r.kind === "remote" ? "sync" : r.kind === "tag" ? "tag" : r.kind === "create" ? "add" : "branch");

  /** `name` split in runs that are matched or not, for the highlight. */
  function runs(name: string, ws: readonly string[]): { text: string; hit: boolean }[] {
    const hit = new Set(highlight(ws, name));
    if (hit.size === 0) return [{ text: name, hit: false }];
    const out: { text: string; hit: boolean }[] = [];
    for (let i = 0; i < name.length; i++) {
      const h = hit.has(i);
      const last = out.at(-1);
      if (last && last.hit === h) last.text += name[i];
      else out.push({ text: name[i]!, hit: h });
    }
    return out;
  }
  const files = (n: number) => `${n} file${n === 1 ? "" : "s"}`;
</script>

{#if ctl.open}
  <!-- Clicking the backdrop closes; the keyboard equivalent is Escape in the input. -->
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="backdrop" onclick={close}></div>
  <div class="switcher" role="dialog" aria-modal="true" aria-label="Switch branch" data-testid="branch-switcher">
    <input
      role="combobox"
      aria-expanded="true"
      aria-controls="rpt-branch-list"
      aria-autocomplete="list"
      aria-activedescendant={ctl.current ? `rpt-branch-${ctl.rows.indexOf(ctl.current)}` : undefined}
      aria-label="Branch"
      placeholder="Switch branch, or type a name to create one"
      data-testid="branch-input"
      spellcheck="false"
      autocomplete="off"
      value={ctl.query}
      oninput={(e) => ctl.setQuery(e.currentTarget.value)}
      {onkeydown}
      {@attach autofocus}
    />
    <ul id="rpt-branch-list" role="listbox" aria-label="Branches" bind:this={listEl}>
      {#each ctl.rows as row, i (row.key)}
        <!-- Options are chosen with the arrow keys in the input (aria-activedescendant). -->
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          id="rpt-branch-{i}"
          role="option"
          aria-selected={row === ctl.current}
          class:current={row === ctl.current}
          class:create={row.kind === "create"}
          data-testid="branch-option"
          data-kind={row.kind}
          onclick={() => void ctl.choose(row).then(restoreFocus)}
          onpointermove={() => ctl.hover(i)}
        >
          <span class="icon"><Icon name={icon(row)} size="sm" /></span>
          {#if row.kind === "create"}
            <span class="name">Create branch <strong>{row.name}</strong> from {row.start}</span>
            <span class="pills"><span class="muted">⇥ start point</span></span>
          {:else}
            <span class="name">
              {#each runs(row.name, ctl.words) as r, k (k)}{#if r.hit}<mark>{r.text}</mark>{:else}{r.text}{/if}{/each}
            </span>
            <span class="pills">
              {#if row.previous}<span class="pill prev" data-testid="pill-previous">previous</span>{/if}
              {#if row.current}<span class="pill cur" data-testid="pill-current"><Icon name="check" size="sm" /> current</span>{/if}
              {#if row.ahead > 0 || row.behind > 0}
                <span class="pill count" data-testid="pill-counts" aria-label="{row.behind} behind, {row.ahead} ahead">↓{row.behind} ↑{row.ahead}</span>
              {/if}
              {#if row.parked}<span class="pill parked" data-testid="pill-parked"><span class="dot"></span>parked {files(row.parked)}</span>{/if}
              {#if row.staleDays !== undefined}<span class="pill stale" data-testid="pill-stale">stale {ageText(row.staleDays)}</span>{/if}
              {#if row.kind === "remote"}<span class="pill remote" data-testid="pill-remote">creates tracking branch</span>{/if}
              {#if row.kind === "tag"}<span class="pill remote">tag</span>{/if}
              {#if row.author}<span class="author">{row.author}</span>{/if}
            </span>
          {/if}
        </li>
      {:else}
        <li class="none" role="presentation">{ctl.loading ? "Reading branches…" : "No branch matches. Keep typing to name a new one."}</li>
      {/each}
      {#if ctl.filtered.more > 0}
        <li class="none" role="presentation" data-testid="branch-more">+{ctl.filtered.more} more: keep typing</li>
      {/if}
    </ul>
    {#if ctl.menu}
      <ul class="menu" role="menu" aria-label="Actions for {ctl.menu.row.name}" data-testid="branch-menu">
        {#each ctl.menu.items as item, k (item.id)}
          <li role="menuitem" aria-current={k === ctl.menu.index} class:current={k === ctl.menu.index} data-testid="branch-menu-item">{item.label}</li>
        {/each}
      </ul>
    {/if}
    <div class="foot">
      {#if ctl.error}
        <span class="line err" role="alert" data-testid="branch-error">{ctl.error}</span>
      {:else if ctl.plan}
        <span class="line" class:warn={ctl.plan.blocked} data-testid="branch-plan">{ctl.plan.text}</span>
      {:else}
        <span class="line muted" data-testid="branch-plan"></span>
      {/if}
      <span class="keys" aria-hidden="true">
        <span><Kbd keys="Enter" size="sm" /> switch</span>
        <span><Kbd keys="Mod+Enter" size="sm" /> worktree</span>
        <span><Kbd keys="Alt+Enter" size="sm" /> more</span>
      </span>
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: var(--rt-bg-overlay);
    z-index: var(--rt-z-dialog);
  }
  .switcher {
    position: fixed;
    z-index: calc(var(--rt-z-dialog) + 1);
    top: 10vh;
    left: 50%;
    transform: translateX(-50%);
    width: min(640px, calc(100vw - 32px));
    background: var(--rt-surface-2);
    color: var(--rt-fg);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-lg);
    box-shadow: var(--rt-elev-3);
    overflow: hidden;
    font: var(--rt-font-body);
  }
  input {
    width: 100%;
    padding: var(--rt-space-5) var(--rt-space-6);
    border: 0;
    border-bottom: 1px solid var(--rt-border);
    background: transparent;
    color: var(--rt-fg);
    font: inherit;
    font-size: var(--rt-text-title);
    outline: none;
  }
  input:focus-visible {
    box-shadow: inset 0 -2px 0 var(--rt-focus);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: var(--rt-space-2);
    max-height: 52vh;
    overflow: auto;
  }
  li {
    display: flex;
    align-items: center;
    gap: var(--rt-space-4);
    min-height: 30px;
    padding: 0 var(--rt-space-4);
    border-radius: var(--rt-radius-md);
    cursor: pointer;
  }
  li.current {
    background: var(--rt-bg-selected);
  }
  .icon {
    display: inline-flex;
    color: var(--rt-fg-muted);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  mark {
    background: none;
    color: var(--rt-accent);
    font-weight: var(--rt-weight-semibold);
  }
  .pills {
    display: inline-flex;
    align-items: center;
    gap: var(--rt-space-3);
    flex: none;
    font-size: var(--rt-text-small);
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: var(--rt-space-2);
    padding: 0 var(--rt-space-3);
    border-radius: var(--rt-radius-pill);
    background: var(--rt-bg-hover);
    color: var(--rt-fg-muted);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .pill.prev {
    background: var(--rt-accent-subtle);
    color: var(--rt-accent-subtle-fg);
  }
  .pill.cur {
    color: var(--rt-ok-fg);
    background: var(--rt-ok-bg);
  }
  .pill.parked {
    color: var(--rt-warn-fg);
    background: var(--rt-warn-bg);
  }
  .pill.stale {
    color: var(--rt-fg-subtle);
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: currentColor;
  }
  .author,
  .muted {
    color: var(--rt-fg-subtle);
  }
  .none {
    color: var(--rt-fg-muted);
    cursor: default;
  }
  .menu {
    border-top: 1px solid var(--rt-border);
    background: var(--rt-surface-3);
  }
  .menu li.current {
    background: var(--rt-bg-selected);
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--rt-space-5);
    min-height: 32px;
    padding: var(--rt-space-2) var(--rt-space-6);
    border-top: 1px solid var(--rt-border);
    background: var(--rt-bg-panel);
    font-size: var(--rt-text-small);
  }
  .line {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--rt-fg-muted);
  }
  .line.warn {
    color: var(--rt-warn-fg);
  }
  .line.err {
    color: var(--rt-danger-fg);
  }
  .keys {
    display: inline-flex;
    gap: var(--rt-space-5);
    flex: none;
    color: var(--rt-fg-subtle);
  }
  @media (max-width: 520px) {
    .keys {
      display: none;
    }
  }
  @media (prefers-reduced-motion: no-preference) {
    .switcher {
      animation: pop var(--rt-dur-fast) var(--rt-ease-out);
    }
    @keyframes pop {
      from {
        opacity: 0;
        transform: translate(-50%, -4px);
      }
    }
  }
</style>

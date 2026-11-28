<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The command palette (⌘K). Type to find an action; the first character picks a mode: > commands,
     # commits, @ branches and tags (opens the branch switcher), / files, ? help. ↑↓ choose, ↩ runs,
     Esc closes. Every row shows its shortcut; what was run last comes first. -->
<script lang="ts">
  import { fuzzyPositions } from "@tailor-kit/shell";
  import { Icon, Kbd, isMacPlatform } from "@tailor-kit/ui";
  import { tick } from "svelte";

  import { shortcut } from "../shortcuts";
  import type { Palette } from "./controller.svelte";

  let { ctl }: { ctl: Palette } = $props();

  const mac = isMacPlatform();
  let listEl = $state<HTMLElement>();
  let returnFocus: HTMLElement | null = null;

  $effect.pre(() => {
    if (ctl.open) returnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  });

  async function restoreFocus() {
    await tick();
    if (returnFocus?.isConnected) returnFocus.focus();
    returnFocus = null;
  }

  async function close() {
    ctl.close();
    await restoreFocus();
  }

  async function run(row = ctl.current) {
    await ctl.run(row);
    if (!ctl.open) await restoreFocus();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "ArrowDown") ctl.move(1);
    else if (e.key === "ArrowUp") ctl.move(-1);
    else if (e.key === "Enter") void run();
    else if (e.key === "Escape") void close();
    else if (e.key !== "Tab") return;
    e.preventDefault();
    e.stopPropagation();
    void tick().then(() => listEl?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" }));
  }

  const autofocus = (el: HTMLInputElement) => {
    el.focus();
  };

  const keys = (id: string | undefined) => {
    const def = id ? shortcut(id) : undefined;
    return def ? (mac ? def.mac : def.win) : undefined;
  };

  /** `text` in runs that matched `words` or not. */
  function runs(text: string, query: string): { text: string; hit: boolean }[] {
    const at = query === "" ? [] : (fuzzyPositions(query, text) ?? []);
    if (at.length === 0) return [{ text, hit: false }];
    const hit = new Set(at);
    const out: { text: string; hit: boolean }[] = [];
    for (let i = 0; i < text.length; i++) {
      const h = hit.has(i);
      const last = out.at(-1);
      if (last && last.hit === h) last.text += text[i];
      else out.push({ text: text[i]!, hit: h });
    }
    return out;
  }

  const placeholder = $derived(
    ctl.only === "ai" ? "AI: what should it do for the selection?" : "Search commands, or type # commits · @ branches · / files · ? help",
  );
  const label = $derived(ctl.only === "ai" ? "AI actions" : "Command palette");
</script>

{#if ctl.open}
  <!-- Clicking the backdrop closes; the keyboard equivalent is Escape in the input. -->
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="backdrop" onclick={close}></div>
  <div class="palette" role="dialog" aria-modal="true" aria-label={label} data-testid="palette" data-mode={ctl.mode} data-total={ctl.matches.length}>
    <input
      role="combobox"
      aria-expanded="true"
      aria-controls="rpt-palette-list"
      aria-autocomplete="list"
      aria-activedescendant={ctl.current ? `rpt-palette-${ctl.rows.indexOf(ctl.current)}` : undefined}
      aria-label="Command"
      {placeholder}
      data-testid="palette-input"
      spellcheck="false"
      autocomplete="off"
      value={ctl.query}
      oninput={(e) => ctl.setQuery(e.currentTarget.value)}
      {onkeydown}
      {@attach autofocus}
    />
    <ul id="rpt-palette-list" role="listbox" aria-label="Results" bind:this={listEl}>
      {#each ctl.rows as row, i (row.id)}
        {@const k = keys(row.shortcut)}
        <!-- Options are chosen with the arrow keys in the input (aria-activedescendant). -->
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          id="rpt-palette-{i}"
          role="option"
          aria-selected={row === ctl.current}
          class:current={row === ctl.current}
          class:ai={row.ai}
          data-testid="palette-option"
          data-kind={row.kind}
          onclick={() => void run(row)}
          onpointermove={() => ctl.hover(i)}
        >
          <span class="icon"><Icon name={row.icon ?? (row.ai ? "spark" : "chevron-right")} size="sm" /></span>
          <span class="title">
            {#each runs(row.title, ctl.parsed.rest) as r, n (n)}{#if r.hit}<mark>{r.text}</mark>{:else}{r.text}{/if}{/each}
            {#if row.badge}<span class="badge">{row.badge}</span>{/if}
          </span>
          {#if row.detail}<span class="detail">{row.detail}</span>{:else if row.kind === "command"}<span class="detail">{row.group}</span>{/if}
          {#if k}<Kbd keys={k} size="sm" />{/if}
        </li>
      {:else}
        <li class="none" role="presentation">{ctl.loading ? "Searching…" : ctl.mode === "commits" ? "No commit matches." : ctl.mode === "files" ? "No file matches." : "No matching command."}</li>
      {/each}
    </ul>
    <div class="foot">
      {#if ctl.error}
        <span class="line err" role="alert" data-testid="palette-error">{ctl.error}</span>
      {:else if ctl.plan}
        <span class="line" class:warn={ctl.plan.blocked} data-testid="palette-plan">{ctl.plan.text}</span>
      {:else}
        <span class="keys" aria-hidden="true">
          <span><Kbd keys="ArrowUp" size="sm" /><Kbd keys="ArrowDown" size="sm" /> choose</span>
          <span><Kbd keys="Enter" size="sm" /> run</span>
          <span><kbd>?</kbd> help</span>
        </span>
      {/if}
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
  .palette {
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
  li.ai .icon {
    color: var(--rt-ai, var(--rt-accent));
  }
  .title {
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
  .badge {
    margin-left: var(--rt-space-3);
    padding: 0 var(--rt-space-3);
    border-radius: var(--rt-radius-pill);
    background: var(--rt-bg-hover);
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
  }
  .detail {
    flex: none;
    max-width: 45%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--rt-fg-subtle);
    font-size: var(--rt-text-small);
  }
  .none {
    color: var(--rt-fg-muted);
    cursor: default;
  }
  .keys {
    display: inline-flex;
    gap: var(--rt-space-6);
  }
  .line {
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
  .foot {
    display: flex;
    gap: var(--rt-space-6);
    padding: var(--rt-space-2) var(--rt-space-6);
    border-top: 1px solid var(--rt-border);
    background: var(--rt-bg-panel);
    color: var(--rt-fg-subtle);
    font-size: var(--rt-text-small);
    min-height: 28px;
    align-items: center;
  }
  kbd {
    font: var(--rt-font-small);
  }
  @media (prefers-reduced-motion: no-preference) {
    .palette {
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

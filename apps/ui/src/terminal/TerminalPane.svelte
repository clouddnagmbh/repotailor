<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- One terminal session: an xterm.js grid wired to the store. The pane stays mounted while its
     tab is hidden, so its scrollback is kept. -->
<script lang="ts">
  import { FitAddon } from "@xterm/addon-fit";
  import { SearchAddon } from "@xterm/addon-search";
  import { Terminal } from "@xterm/xterm";
  import "@xterm/xterm/css/xterm.css";
  import { onMount, untrack } from "svelte";

  import type { TerminalSession } from "../commands/types";
  import type { TerminalStore } from "./terminal-state.svelte";
  import { isSearchShortcut, regexProblem, toHex } from "./search-model";
  import TerminalSearch from "./TerminalSearch.svelte";
  import { terminalSettings } from "./terminal-state.svelte";

  let { store, session, visible }: { store: TerminalStore; session: TerminalSession; visible: boolean } = $props();

  let host: HTMLDivElement;
  let term: Terminal | undefined;
  let fit: FitAddon | undefined;
  let search: SearchAddon | undefined;
  let announced = false;

  // The search bar. Highlight colours come from the --rt-* tokens (light and dark follow them).
  let searching = $state(false);
  let query = $state("");
  let caseSensitive = $state(false);
  let regex = $state(false);
  let matchIndex = $state(0);
  let matchCount = $state(0);
  const mac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);

  function decorations() {
    const hl = toHex(css("--rt-accent-subtle", ""), "#e0d27a");
    const active = toHex(css("--rt-accent-solid", ""), "#3e63dd");
    return {
      matchBackground: hl,
      matchBorder: active,
      matchOverviewRuler: hl,
      activeMatchBackground: active,
      activeMatchBorder: toHex(css("--rt-accent-solid-fg", ""), "#ffffff"),
      activeMatchColorOverviewRuler: active,
    };
  }

  function find(forward: boolean, incremental: boolean) {
    if (!search) return;
    if (!query || (regex && regexProblem(query))) {
      search.clearDecorations();
      matchIndex = 0;
      matchCount = 0;
      return;
    }
    const options = { caseSensitive, regex, incremental, decorations: decorations() };
    try {
      const found = forward ? search.findNext(query, options) : search.findPrevious(query, options);
      // No event comes for an empty result, so a stale count would stay.
      if (!found) {
        matchCount = 0;
        matchIndex = 0;
      }
    } catch {
      matchCount = 0;
    }
  }

  function openSearch() {
    searching = true;
    const selected = term?.getSelection();
    if (selected && !selected.includes("\n")) query = selected;
  }

  function closeSearch() {
    searching = false;
    search?.clearDecorations();
    matchCount = 0;
    matchIndex = 0;
    term?.focus();
  }

  function css(name: string, fallback: string): string {
    return getComputedStyle(host).getPropertyValue(name).trim() || fallback;
  }

  function refit() {
    if (!term || !fit || !visible || host.clientWidth === 0 || host.clientHeight === 0) return;
    try {
      fit.fit();
    } catch {
      return;
    }
    store.resize(session.id, term.rows, term.cols);
  }

  onMount(() => {
    // svelte-ignore state_referenced_locally
    const id = session.id;
    term = new Terminal({
      fontSize: terminalSettings.fontSize,
      fontFamily: css("--rt-font-mono", "monospace"),
      cursorBlink: true,
      allowProposedApi: true, // the search highlights are decorations
      scrollback: 5000,
      theme: { background: css("--rt-bg", "#ffffff"), foreground: css("--rt-fg", "#000000") },
    });
    fit = new FitAddon();
    term.loadAddon(fit);
    search = new SearchAddon({ highlightLimit: 1000 });
    term.loadAddon(search);
    const results = search.onDidChangeResults(({ resultIndex, resultCount }) => {
      matchCount = resultCount;
      matchIndex = Math.max(0, resultIndex);
    });
    // The shortcut is taken here, so the shell never sees it; plain Ctrl+F still reaches readline.
    term.attachCustomKeyEventHandler((e) => {
      if (e.type === "keydown" && isSearchShortcut(e, mac)) {
        e.preventDefault();
        openSearch();
        return false;
      }
      return true;
    });
    term.open(host);
    const detach = store.attach(id, (bytes) => term?.write(bytes));
    const data = term.onData((text) => store.write(id, text));
    const binary = term.onBinary((text) => store.write(id, text));
    const observer = new ResizeObserver(() => refit());
    observer.observe(host);
    refit();
    return () => {
      observer.disconnect();
      results.dispose();
      search = undefined;
      data.dispose();
      binary.dispose();
      detach();
      term?.dispose();
      term = undefined;
    };
  });

  $effect(() => {
    const size = terminalSettings.fontSize;
    untrack(() => {
      if (term) {
        term.options.fontSize = size;
        refit();
      }
    });
  });

  $effect(() => {
    if (visible) {
      untrack(() => {
        refit();
        term?.focus();
      });
    }
  });

  $effect(() => {
    const code = session.exited;
    if (code !== undefined && !announced) {
      announced = true;
      untrack(() => term?.write(`\r\n[the shell ended with exit code ${code}]\r\n`));
    }
  });
</script>

<div class="wrap" class:hidden={!visible}>
  <div class="pane" bind:this={host} data-testid="terminal-pane" data-session={session.id}></div>
  {#if searching}
    <TerminalSearch bind:query bind:caseSensitive bind:regex index={matchIndex} count={matchCount} onfind={find} onclose={closeSearch} />
  {/if}
</div>

<style>
  .wrap {
    position: relative;
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }
  .wrap.hidden {
    display: none;
  }
  .pane {
    flex: 1;
    min-height: 0;
    padding: var(--rt-space-2) var(--rt-space-3);
    background: var(--rt-bg);
  }
</style>

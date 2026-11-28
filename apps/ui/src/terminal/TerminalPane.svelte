<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- One terminal session: an xterm.js grid wired to the store. The pane stays mounted while its
     tab is hidden, so its scrollback is kept. -->
<script lang="ts">
  import { FitAddon } from "@xterm/addon-fit";
  import { Terminal } from "@xterm/xterm";
  import "@xterm/xterm/css/xterm.css";
  import { onMount, untrack } from "svelte";

  import type { TerminalSession } from "../commands/types";
  import type { TerminalStore } from "./terminal-state.svelte";
  import { terminalSettings } from "./terminal-state.svelte";

  let { store, session, visible }: { store: TerminalStore; session: TerminalSession; visible: boolean } = $props();

  let host: HTMLDivElement;
  let term: Terminal | undefined;
  let fit: FitAddon | undefined;
  let announced = false;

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
      scrollback: 5000,
      theme: { background: css("--rt-bg", "#ffffff"), foreground: css("--rt-fg", "#000000") },
    });
    fit = new FitAddon();
    term.loadAddon(fit);
    term.open(host);
    const detach = store.attach(id, (bytes) => term?.write(bytes));
    const data = term.onData((text) => store.write(id, text));
    const binary = term.onBinary((text) => store.write(id, text));
    const observer = new ResizeObserver(() => refit());
    observer.observe(host);
    refit();
    return () => {
      observer.disconnect();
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

<div class="pane" class:hidden={!visible} bind:this={host} data-testid="terminal-pane" data-session={session.id}></div>

<style>
  .pane {
    flex: 1;
    min-height: 0;
    padding: var(--rt-space-2) var(--rt-space-3);
    background: var(--rt-bg);
  }
  .pane.hidden {
    display: none;
  }
</style>

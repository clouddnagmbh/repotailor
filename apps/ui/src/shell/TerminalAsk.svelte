<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 8, strand A: the first Ctrl+` asks once, in one line, whether to turn the built-in
     terminal on (it stays off unless you say yes). Enter turns it on and opens it, Escape or
     "Not now" leaves it off. -->
<script lang="ts">
  import { Button, Icon } from "@tailor-kit/ui";
  import { onMount, tick } from "svelte";

  import type { AppState } from "../state/app.svelte";
  import { saveTerminalSettings, terminalSettings, terminalStore } from "../terminal/terminal-state.svelte";

  let { app }: { app: AppState } = $props();

  // svelte-ignore state_referenced_locally
  const terminal = terminalStore(app);
  let asking = $state(false);
  let yes = $state<HTMLButtonElement>();

  onMount(() => {
    const key = (e: KeyboardEvent) => {
      if (!(e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey && (e.key === "`" || e.code === "Backquote"))) return;
      if (terminalSettings.enabled || !app.activeTab) return;
      e.preventDefault();
      e.stopPropagation();
      asking = true;
      void tick().then(() => yes?.focus());
    };
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  });

  async function turnOn() {
    asking = false;
    saveTerminalSettings({ enabled: true });
    await tick();
    await terminal.toggle();
  }
</script>

{#if asking}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="ask"
    role="group"
    aria-label="Turn on the built-in terminal"
    data-testid="terminal-ask"
    onkeydown={(e) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        asking = false;
      }
    }}
  >
    <Icon name="code" size="sm" />
    <span>Turn on the built-in terminal? It runs your own shell in this repository.</span>
    <Button size="sm" variant="primary" bind:element={yes} data-testid="terminal-ask-yes" onclick={turnOn}>Turn on</Button>
    <Button size="sm" variant="ghost" onclick={() => (asking = false)}>Not now</Button>
  </div>
{/if}

<style>
  .ask {
    display: flex;
    align-items: center;
    gap: var(--rt-space-4);
    padding: var(--rt-space-3) var(--rt-space-5);
    border-top: 1px solid var(--rt-border);
    background: var(--rt-info-bg);
    color: var(--rt-info-fg);
    font: var(--rt-font-small);
  }
  .ask span {
    flex: 1;
    min-width: 0;
  }
</style>

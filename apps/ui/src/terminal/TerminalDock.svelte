<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The built-in terminal (wave 7, strand A): a panel at the bottom with a tab per session of the
     active repository. Off by default: nothing is rendered and Ctrl+` does nothing. -->
<script lang="ts">
  import { Icon } from "@tailor-kit/ui";
  import { onMount, untrack } from "svelte";

  import type { AppState } from "../state/app.svelte";
  import TerminalPane from "./TerminalPane.svelte";
  import { loadTerminalSettings, terminalSettings, terminalStore } from "./terminal-state.svelte";

  let { app, hidden = false }: { app: AppState; hidden?: boolean } = $props();

  // svelte-ignore state_referenced_locally
  const store = terminalStore(app);

  // Ctrl+` (also on macOS, where ⌘` belongs to the system). Capture phase: the terminal itself
  // has the focus when it is used to close the panel.
  onMount(() => {
    void loadTerminalSettings(app.backend);
    const key = (e: KeyboardEvent) => {
      if (e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey && (e.key === "`" || e.code === "Backquote")) {
        if (!terminalSettings.enabled) return;
        e.preventDefault();
        e.stopPropagation();
        void store.toggle();
      }
    };
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  });

  // Switching it off ends every session; switching it on starts listening.
  $effect(() => {
    if (terminalSettings.enabled) {
      untrack(() => void store.start());
    } else {
      untrack(() => {
        for (const s of [...store.sessions]) void store.close(s.id);
        store.open = false;
        store.stop();
      });
    }
  });

  // A repository that is closed takes its terminals with it.
  $effect(() => {
    void app.set.tabs.map((t) => t.id).join("\n");
    if (terminalSettings.enabled) untrack(() => void store.closeOrphans());
  });

  const shown = $derived(terminalSettings.enabled && store.open && !hidden && app.activeTab !== null);
  const label = (shell: string) => shell.split(/[\\/]/).pop() ?? shell;
</script>

{#if terminalSettings.enabled && app.activeTab}
  <section class="dock" class:off={!shown} data-testid="terminal-panel" aria-label="Terminal" hidden={!shown}>
    <div class="tabs" role="tablist" aria-label="Terminal sessions">
      {#each store.mine as s, i (s.id)}
        <span class="tab" class:current={s.id === store.current?.id}>
          <button role="tab" aria-selected={s.id === store.current?.id} data-testid="terminal-tab" onclick={() => store.choose(s.id)}>
            {label(s.shell)} {i + 1}{s.exited !== undefined ? " (ended)" : ""}
          </button>
          <button class="x" aria-label="Close terminal {i + 1}" data-testid="terminal-close" onclick={() => void store.close(s.id)}>
            <Icon name="close" size="sm" />
          </button>
        </span>
      {/each}
      <button class="add" aria-label="New terminal" title="New terminal" data-testid="terminal-new" onclick={() => void store.create()}>
        <Icon name="plus" size="sm" />
      </button>
      <span class="grow"></span>
      <button class="x" aria-label="Hide terminal" title="Hide terminal (Ctrl+`)" data-testid="terminal-hide" onclick={() => (store.open = false)}>
        <Icon name="chevron-down" size="sm" />
      </button>
    </div>
    {#if store.error}<p class="error" role="alert">{store.error}</p>{/if}
    <div class="panes">
      {#each store.sessions as s (s.id)}
        <TerminalPane {store} session={s} visible={shown && s.id === store.current?.id} />
      {/each}
    </div>
  </section>
{/if}

<style>
  .dock {
    display: flex;
    flex-direction: column;
    height: 280px;
    min-height: 0;
    border-top: 1px solid var(--rt-border);
    background: var(--rt-bg);
  }
  .dock[hidden] {
    display: none;
  }
  .tabs {
    display: flex;
    align-items: center;
    gap: var(--rt-space-2);
    padding: 2px var(--rt-space-3);
    border-bottom: 1px solid var(--rt-border);
    background: var(--rt-bg-panel);
    font-size: var(--rt-text-small);
  }
  .tab {
    display: inline-flex;
    align-items: center;
    border-radius: var(--rt-radius-md);
  }
  .tab.current {
    font-weight: 600;
    background: var(--rt-bg);
  }
  .grow {
    flex: 1;
  }
  .panes {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }
  .error {
    color: var(--rt-danger);
    margin: var(--rt-space-2) var(--rt-space-4);
    font-size: var(--rt-text-small);
  }
</style>

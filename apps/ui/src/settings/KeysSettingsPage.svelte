<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Keyboard: Vim keys in the lists, off by default. Per device. -->
<script lang="ts">
  import type { Backend } from "../commands/backend";
  import { keyboardSettings } from "./keys-store.svelte";

  // The page needs nothing from the backend; the settings view passes it to every page.
  const _props: { backend: Backend } = $props();
</script>

<section aria-labelledby="keys-title">
  <h2 id="keys-title">Keyboard</h2>
  <label class="check">
    <input type="checkbox" checked={keyboardSettings.vim} onchange={(e) => keyboardSettings.setVim(e.currentTarget.checked)} />
    Vim keys
  </label>
  <p class="hint">
    In the lists (history graph, changes, files, file history): <kbd>j</kbd> <kbd>k</kbd> move, <kbd>g</kbd><kbd>g</kbd> and
    <kbd>G</kbd> jump to the first and last item, <kbd>Ctrl</kbd>+<kbd>d</kbd> and <kbd>Ctrl</kbd>+<kbd>u</kbd> move half a page,
    <kbd>h</kbd> and <kbd>l</kbd> close and open folders, <kbd>/</kbd> finds, <kbd>n</kbd> and <kbd>N</kbd> go to the next and
    previous match, <kbd>Enter</kbd> opens. The keys never act while you type in a text field.
  </p>
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-4);
    max-width: 520px;
  }
  h2 {
    font-size: 15px;
    margin: 0;
  }
  .check {
    display: flex;
    gap: var(--rt-space-3);
    align-items: center;
  }
  .hint {
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
    margin: 0;
  }
  kbd {
    font: var(--rt-font-mono, monospace);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-sm, 3px);
    padding: 0 3px;
  }
</style>

<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<!-- Settings "Terminal" (wave 7, strand A): the built-in terminal is off by default. These
     choices belong to this window (browser storage), not to the repository. -->
<script lang="ts">
  import type { Backend } from "../commands/backend";
  import { MAX_FONT_SIZE, MIN_FONT_SIZE, saveTerminalSettings, terminalSettings } from "./terminal-state.svelte";

  // The page keeps its choices in this window; the backend is not needed.
  let {}: { backend: Backend } = $props();

</script>

<section data-testid="settings-terminal">
  <h2>Terminal</h2>
  <label class="check">
    <input type="checkbox" checked={terminalSettings.enabled} onchange={(e) => saveTerminalSettings({ enabled: e.currentTarget.checked })} />
    <span>Built-in terminal</span>
  </label>
  <p class="hint">
    Your own shell in the working tree of the repository, in a panel at the bottom (Ctrl+`).
    GitTailor sends nothing anywhere because of it. What you type there is not part of the undo list, like in any other terminal.
  </p>
  <label class="field">
    <span>Shell (empty: your login shell)</span>
    <input
      type="text"
      placeholder="/bin/zsh"
      value={terminalSettings.shell}
      disabled={!terminalSettings.enabled}
      onchange={(e) => saveTerminalSettings({ shell: e.currentTarget.value.trim() })}
    />
  </label>
  <label class="field narrow">
    <span>Font size</span>
    <input
      type="number"
      min={MIN_FONT_SIZE}
      max={MAX_FONT_SIZE}
      value={terminalSettings.fontSize}
      disabled={!terminalSettings.enabled}
      onchange={(e) => saveTerminalSettings({ fontSize: Number(e.currentTarget.value) })}
    />
  </label>
  <p class="hint">A change of the shell applies to terminals you open next.</p>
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
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-2);
    font-size: var(--rt-text-small);
    color: var(--rt-fg-muted);
  }
  .field.narrow {
    width: 120px;
  }
  .field input {
    font: inherit;
    color: var(--rt-fg);
    background: var(--rt-bg);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md);
    padding: var(--rt-space-3) var(--rt-space-4);
  }
  .hint {
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
    margin: 0;
  }
</style>

<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The time machine's settings for the active repository (`.git/repotailor/config`, section
     `[timeMachine]`, readable with `git config -f`): snapshots on a timer on or off, how often,
     how long points are kept, and the size above which a file is not kept. Snapshots before an
     action are always taken. -->
<script lang="ts">
  import { BackendError, type Backend } from "../commands/backend";
  import type { TimeMachineSettings } from "../commands/types";

  let { backend }: { backend: Backend } = $props();

  const MB = 1024 * 1024;

  let settings = $state<TimeMachineSettings | null>(null);
  let minutes = $state(5);
  let days = $state(14);
  let megabytes = $state(10);
  let error = $state<string | null>(null);
  let saved = $state(false);

  function show(s: TimeMachineSettings): void {
    settings = s;
    minutes = s.interval_minutes;
    days = s.keep_days;
    megabytes = Math.max(1, Math.round(s.max_file_bytes / MB));
  }

  $effect(() => {
    void backend.timeMachine.settings().then(show, (e) => (error = BackendError.from(e).message));
  });

  async function save(next: TimeMachineSettings): Promise<void> {
    error = null;
    saved = false;
    try {
      show(await backend.timeMachine.setSettings(next));
      saved = true;
    } catch (e) {
      error = BackendError.from(e).message;
    }
  }

  const whole = (n: number) => Math.max(1, Math.round(Number.isFinite(n) ? n : 1));
</script>

<section aria-labelledby="tm-title">
  <h2 id="tm-title">Time machine</h2>
  {#if settings}
    <label class="check">
      <input
        type="checkbox"
        checked={settings.enabled}
        onchange={(e) => save({ ...settings!, enabled: e.currentTarget.checked })}
      />
      Take snapshots while I work
    </label>
    <p class="hint">
      A snapshot keeps every changed and new file, the index and the branches of this repository under
      <code>refs/repotailor/</code>, without touching your files. Snapshots before each action are always taken, so
      every action can be taken back.
    </p>
    <label class="field">
      Every (minutes)
      <input
        type="number"
        min="1"
        step="1"
        disabled={!settings.enabled}
        bind:value={minutes}
        onchange={() => save({ ...settings!, interval_minutes: whole(minutes) })}
      />
    </label>
    <label class="field">
      Keep points for (days)
      <input
        type="number"
        min="1"
        step="1"
        bind:value={days}
        onchange={() => save({ ...settings!, keep_days: whole(days) })}
      />
    </label>
    <label class="field">
      Skip files larger than (MB)
      <input
        type="number"
        min="1"
        step="1"
        bind:value={megabytes}
        onchange={() => save({ ...settings!, max_file_bytes: whole(megabytes) * MB })}
      />
    </label>
    <p class="hint">The newest snapshot is always kept. Settings apply to the active repository only.</p>
    {#if saved}<p class="saved" role="status">Saved</p>{/if}
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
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
    width: 200px;
  }
  .field input {
    font: inherit;
    color: var(--rt-fg);
    background: var(--rt-bg);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md);
    padding: var(--rt-space-3) var(--rt-space-4);
  }
  .hint,
  .saved {
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
    margin: 0;
  }
  .error {
    color: var(--rt-danger);
    margin: 0;
  }
</style>

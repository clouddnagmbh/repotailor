<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Background fetch: keeps "behind" current by asking the remote now and then. Per device. -->
<script lang="ts">
  import { BackendError, type Backend } from "../commands/backend";
  import type { SyncSettings } from "../commands/types";

  let { backend }: { backend: Backend } = $props();

  let settings = $state<SyncSettings | null>(null);
  let minutes = $state(5);
  let error = $state<string | null>(null);
  let saved = $state(false);

  $effect(() => {
    void backend.workspace.syncSettings().then(
      (s) => {
        settings = s;
        minutes = Math.max(1, Math.round(s.interval_secs / 60));
      },
      (e) => (error = BackendError.from(e).message),
    );
  });

  async function save(next: SyncSettings) {
    error = null;
    saved = false;
    try {
      settings = await backend.workspace.setSyncSettings(next);
      minutes = Math.max(1, Math.round(settings.interval_secs / 60));
      saved = true;
    } catch (e) {
      error = BackendError.from(e).message;
    }
  }
</script>

<section aria-labelledby="sync-title">
  <h2 id="sync-title">Synchronisation</h2>
  {#if settings}
    <label class="check">
      <input
        type="checkbox"
        checked={settings.background_fetch}
        onchange={(e) => save({ ...settings!, background_fetch: e.currentTarget.checked })}
      />
      Fetch in the background
    </label>
    <p class="hint">
      RepoTailor asks each open repository's remote what is new, so the number of commits to pull stays current. It only
      updates remote-tracking branches; your branches and files stay as they are. It talks to no one but the remote.
    </p>
    <label class="field">
      Every (minutes)
      <input
        type="number"
        min="1"
        step="1"
        disabled={!settings.background_fetch}
        bind:value={minutes}
        onchange={() => save({ ...settings!, interval_secs: Math.max(60, Math.round(minutes) * 60) })}
      />
    </label>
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
    width: 160px;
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

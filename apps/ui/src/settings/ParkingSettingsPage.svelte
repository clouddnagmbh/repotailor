<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Switching branches without a stash: on or off, per repository (`.git/repotailor/config`). -->
<script lang="ts">
  import { BackendError, type Backend } from "../commands/backend";
  import type { ParkingSettings } from "../commands/types";

  let { backend }: { backend: Backend } = $props();

  let settings = $state<ParkingSettings | null>(null);
  let error = $state<string | null>(null);
  let saved = $state(false);

  $effect(() => {
    void backend.parking.settings().then(
      (s) => (settings = s),
      (e) => (error = BackendError.from(e).message),
    );
  });

  async function save(next: ParkingSettings) {
    error = null;
    saved = false;
    try {
      settings = await backend.parking.setSettings(next);
      saved = true;
    } catch (e) {
      error = BackendError.from(e).message;
    }
  }
</script>

<section aria-labelledby="parking-title">
  <h2 id="parking-title">Switching branches</h2>
  {#if settings}
    <label class="check">
      <input type="checkbox" checked={settings.enabled} onchange={(e) => save({ enabled: e.currentTarget.checked })} />
      Park open changes when I switch branches
    </label>
    <p class="hint">
      RepoTailor keeps your open changes safe under <code>refs/repotailor/parked</code>, checks the other branch out clean and
      brings the changes back when you return. Git can read them (<code>git stash show -p</code>). Off: a switch that
      would overwrite open changes is refused, as in plain Git. This is stored for the current repository.
    </p>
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
  .hint {
    margin: 0;
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
  }
  .saved {
    margin: 0;
    color: var(--rt-fg-muted);
  }
  .error {
    margin: 0;
    color: var(--rt-danger, #c0392b);
  }
</style>

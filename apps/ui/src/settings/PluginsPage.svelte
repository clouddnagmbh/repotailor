<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The installed plugins: what each one contributes, on or off, install a `.wasm`, remove.
     Plugins run in a sandbox without network, files or storage; a failing plugin never breaks a
     diff or a merge (the line diff and Git's own merge take over). -->
<script lang="ts">
  import { BackendError, type Backend } from "../commands/backend";
  import type { PluginInfo } from "../commands/types";

  let { backend }: { backend: Backend } = $props();

  let plugins = $state<PluginInfo[]>([]);
  let error = $state<string | null>(null);

  async function run(step: () => Promise<PluginInfo[]>) {
    error = null;
    try {
      plugins = await step();
    } catch (e) {
      error = BackendError.from(e).message;
    }
  }

  $effect(() => {
    void run(() => backend.plugins.list());
  });

  const patterns = (info: PluginInfo, kind: "differ" | "merger") =>
    (info.contributes[kind] ?? []).map((c) => `${c.title}: ${c.patterns.join(", ")}`);
</script>

<section aria-labelledby="plugins-title">
  <h2 id="plugins-title">Plugins</h2>
  <p class="hint">
    Plugins run in a sandbox with no network, no files and no storage. If one fails, the line diff and Git's own merge
    take over.
  </p>
  <ul>
    {#each plugins as p (p.id)}
      <li data-testid="plugin" data-plugin={p.id}>
        <label class="check">
          <input
            type="checkbox"
            checked={p.enabled}
            onchange={(e) => run(() => backend.plugins.setEnabled(p.id, e.currentTarget.checked))}
          />
          <strong>{p.name}</strong>
          <span class="muted">{p.version} · {p.license}{p.bundled ? " · built in" : ""}</span>
        </label>
        <p class="muted">{p.description}</p>
        {#each patterns(p, "differ") as line}<p class="muted">Structure diff, {line}</p>{/each}
        {#each patterns(p, "merger") as line}<p class="muted">Merge, {line}</p>{/each}
        {#if p.problem}<p class="error" role="alert">{p.problem}</p>{/if}
        {#if !p.bundled}
          <button type="button" onclick={() => run(() => backend.plugins.remove(p.id))}>Remove</button>
        {/if}
      </li>
    {/each}
  </ul>
  <div><button type="button" onclick={() => run(() => backend.plugins.install())}>Install a plugin…</button></div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-4);
    max-width: 640px;
  }
  h2 {
    font-size: 15px;
    margin: 0;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-4);
  }
  p {
    margin: 0;
  }
  .check {
    display: flex;
    gap: var(--rt-space-3);
    align-items: center;
  }
  .hint,
  .muted {
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
  }
  .error {
    color: var(--rt-danger, #c0392b);
  }
</style>

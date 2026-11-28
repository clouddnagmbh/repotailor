<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The settings page "AI" (wave 4, strand E): which providers RepoTailor may talk to, with the user's
     own key (kept in the system keychain) or a local model. The dialog itself is the kit's. -->
<script lang="ts">
  import { SettingsDialog, providerInfo, setAiHost } from "@tailor-kit/ai-ui";
  import { Button } from "@tailor-kit/ui";

  import { AiHostState } from "../ai/host.svelte";
  import { BackendError, type Backend } from "../commands/backend";

  let { backend }: { backend: Backend } = $props();

  let open = $state(false);
  let error = $state<string | null>(null);
  // svelte-ignore state_referenced_locally
  const host = new AiHostState(backend, () => {
    open = false;
    void load();
  });
  setAiHost(host);

  async function load() {
    try {
      await host.reload();
      error = null;
    } catch (e) {
      error = BackendError.from(e).message;
    }
  }
  $effect(() => {
    void load();
  });

  const profiles = $derived(host.settings?.profiles ?? []);
</script>

<section aria-labelledby="ai-title">
  <h2 id="ai-title">AI</h2>
  <p class="hint">
    Off until you set it up. RepoTailor has two AI tasks: suggest a commit message and explain a commit, a diff, a conflict
    or your changes. It uses your own key (kept in the system keychain) or a model on your machine, and talks to nobody
    else. Every call asks first: you see where it goes, how big it is and how many secrets were replaced by ***, and send
    it with one click. Nothing is applied without you.
  </p>
  {#if profiles.length === 0}
    <p data-testid="ai-status">No provider is set up. AI is off.</p>
  {:else}
    <ul data-testid="ai-status-profiles">
      {#each profiles as p (p.id)}
        <li data-testid="ai-status-profile">{p.label}: {providerInfo(p.provider).label}, {p.model}</li>
      {/each}
    </ul>
  {/if}
  <div><Button variant="primary" data-testid="ai-configure" onclick={() => (open = true)}>{profiles.length === 0 ? "Set up AI…" : "Change…"}</Button></div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if open}<SettingsDialog />{/if}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-4);
    max-width: 560px;
  }
  h2 {
    font-size: 15px;
    margin: 0;
  }
  p,
  ul {
    margin: 0;
  }
  ul {
    padding-left: var(--rt-space-5);
  }
  .hint {
    color: var(--rt-fg-muted);
  }
  .error {
    color: var(--rt-danger, #b3261e);
  }
</style>

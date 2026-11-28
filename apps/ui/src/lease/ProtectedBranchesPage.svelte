<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Protected branches of the current repository (`.git/repotailor/config`, `[protected]`): never force pushed, their
     published commits never rewritten. The default set, own patterns, or none. -->
<script lang="ts">
  import { Button, TextArea } from "@tailor-kit/ui";

  import { BackendError, type Backend } from "../commands/backend";
  import type { ProtectedBranches } from "../commands/types";

  let { backend }: { backend: Backend } = $props();

  const DEFAULT = ["main", "master", "release/*"];

  let current = $state<ProtectedBranches | null>(null);
  let text = $state("");
  let error = $state<string | null>(null);
  let saved = $state(false);

  function show(p: ProtectedBranches) {
    current = p;
    text = (p.source === "default" ? DEFAULT : p.patterns).join("\n");
  }

  $effect(() => {
    void backend.lease.protected().then(show, (e) => (error = BackendError.from(e).message));
  });

  const patterns = () =>
    text
      .split(/[\n,]/)
      .map((p) => p.trim())
      .filter((p) => p !== "");

  async function save(next: ProtectedBranches) {
    error = null;
    saved = false;
    try {
      show(await backend.lease.setProtected(next));
      saved = true;
    } catch (e) {
      error = BackendError.from(e).message;
    }
  }
</script>

<section aria-labelledby="protected-title" data-testid="protected-page">
  <h2 id="protected-title">Protected branches</h2>
  {#if current}
    <p class="hint">
      RepoTailor never force pushes a protected branch and never rewrites its published commits. One pattern per line;
      <code>*</code> stands for any part of a name without <code>/</code> (<code>release/*</code>). Stored for the
      current repository in <code>.git/repotailor/config</code>.
    </p>
    <p class="state" data-testid="protected-source">
      {#if current.source === "default"}
        Using the default: main, master and release/*.
      {:else if current.patterns.length === 0}
        Nothing is protected in this repository.
      {:else}
        This repository has its own list.
      {/if}
    </p>
    <TextArea label="Patterns" rows={5} bind:value={text} data-testid="protected-patterns" spellcheck="false" />
    <div class="actions">
      <Button variant="primary" data-testid="protected-save" onclick={() => save({ patterns: patterns(), source: "repository" })}>Save</Button>
      <Button data-testid="protected-default" onclick={() => save({ patterns: [], source: "default" })}>Use the default</Button>
      <Button data-testid="protected-none" onclick={() => save({ patterns: [], source: "repository" })}>Protect nothing</Button>
    </div>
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
  .actions {
    display: flex;
    gap: var(--rt-space-3);
    flex-wrap: wrap;
  }
  .hint,
  .state {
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

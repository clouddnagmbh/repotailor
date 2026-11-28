<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Strand E: choose the profile for the next commit only. Nothing is written (the choice lives in
     memory until the commit is made), so there is nothing to undo. -->
<script lang="ts">
  import type { GitDialogProps } from "@tailor-kit/git-ui";
  import { Button } from "@tailor-kit/ui";

  import type { Backend } from "../commands/backend";
  import type { Profile } from "../commands/types";

  const dialog: GitDialogProps = $props();
  const close = (result?: unknown) => dialog.close(result);
  const cfg = $derived(dialog.props as {
    backend: Backend;
    profiles: Profile[];
    current: string | null;
    changed: () => Promise<void>;
  });

  let error = $state<string | null>(null);

  async function pick(id: string | null) {
    error = null;
    try {
      await cfg.backend.profiles.assign(id, true);
      await cfg.changed();
      close(id);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }
</script>

<div class="switch" data-testid="profile-switch">
  {#if cfg.profiles.length === 0}
    <p>There are no profiles yet. Add one under "Manage profiles".</p>
  {/if}
  {#each cfg.profiles as p (p.id)}
    <Button
      variant={p.id === cfg.current ? "primary" : "secondary"}
      data-testid="profile-option"
      data-profile={p.id}
      onclick={() => pick(p.id)}
    >
      {p.name}: {p.identity.name} &lt;{p.identity.email}&gt;
    </Button>
  {/each}
  <Button variant="ghost" data-testid="profile-option-rules" onclick={() => pick(null)}>
    Let the rules decide
  </Button>
  <p class="note">Applies to the next commit only.</p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</div>

<style>
  .switch {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-2);
    padding: var(--rt-space-4);
  }
  .note {
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
  }
  .error {
    color: var(--rt-danger, #b00020);
  }
</style>

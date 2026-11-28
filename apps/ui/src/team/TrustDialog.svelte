<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Trusting the hooks of `.repotailor.yml` (wave 4, strand D): shows exactly the commands that would
     run on this computer; trust is tied to this list by its hash. -->
<script lang="ts">
  import type { GitDialogProps } from "@tailor-kit/git-ui";
  import { Banner, Button } from "@tailor-kit/ui";

  import { BackendError, type Backend } from "../commands/backend";
  import type { TeamRules } from "../commands/types";

  type TeamHook = NonNullable<TeamRules["hooks"]>[number];

  const dialog: GitDialogProps = $props();
  const cfg = $derived(dialog.props as { backend: Backend; hash: string; hooks: TeamHook[] });
  let error = $state<string | null>(null);

  async function trust() {
    try {
      await cfg.backend.team.trustHooks(cfg.hash);
      dialog.close(true);
    } catch (e) {
      error = BackendError.from(e).message;
    }
  }
</script>

<div class="body" data-testid="team-trust-dialog">
  <p>
    <code>.repotailor.yml</code> wants to run these commands on your computer, like Git hooks. Read them first: they run with
    your permissions.
  </p>
  <ul>
    {#each cfg.hooks as h (h.hook)}
      <li><strong>{h.hook}</strong> <code>{h.run.join("  ·  ")}</code></li>
    {/each}
  </ul>
  {#if error}<Banner tone="danger" title="Not trusted">{error}</Banner>{/if}
  <div class="row">
    <Button variant="ghost" onclick={() => dialog.close(false)}>Not now</Button>
    <Button data-testid="team-trust-confirm" onclick={trust}>Trust these commands</Button>
  </div>
</div>

<style>
  .body {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-2);
  }
  code {
    word-break: break-word;
  }
  .row {
    display: flex;
    justify-content: flex-end;
    gap: var(--rt-space-3);
  }
</style>

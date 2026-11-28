<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Strand F: the access token for pull requests on a Git host. It goes straight into the OS
     keychain (`ReviewApi.setToken`) and is never read back; "Forget" deletes it again. -->
<script lang="ts">
  import type { GitDialogProps, GitHostBackend } from "@tailor-kit/git-ui";
  import { Button, TextField } from "@tailor-kit/ui";

  const dialog: GitDialogProps = $props();
  const cfg = $derived(dialog.props as { backend: GitHostBackend; host: string; stored: boolean });

  let token = $state("");
  let error = $state<string | null>(null);
  let busy = $state(false);

  async function run(event: SubmitEvent | null, what: "save" | "forget") {
    event?.preventDefault();
    if (busy || (what === "save" && !token.trim())) return;
    busy = true;
    error = null;
    try {
      if (what === "save") await cfg.backend.review.setToken(cfg.host, token);
      else await cfg.backend.review.deleteToken(cfg.host);
      token = "";
      dialog.close(what === "save");
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }
</script>

<form class="token" data-testid="pull-token" onsubmit={(e) => run(e, "save")}>
  <p>
    Creating a pull request on {cfg.host} needs an access token that may write pull requests. RepoTailor
    keeps it in the system keychain only.
  </p>
  <TextField label="Access token" type="password" autocomplete="off" data-testid="pull-token-input" bind:value={token} />
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <div class="buttons">
    {#if cfg.stored}
      <Button variant="ghost" type="button" data-testid="pull-token-forget" onclick={() => run(null, "forget")}>Forget the stored token</Button>
    {/if}
    <Button variant="ghost" type="button" onclick={() => dialog.close(false)}>Cancel</Button>
    <Button variant="primary" type="submit" data-testid="pull-token-save" disabled={busy || !token.trim()}>Save in keychain</Button>
  </div>
</form>

<style>
  .token {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
    padding: var(--rt-space-4);
  }
  p {
    margin: 0;
  }
  .error {
    color: var(--rt-danger, #b00020);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--rt-space-2);
  }
</style>

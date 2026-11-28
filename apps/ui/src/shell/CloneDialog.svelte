<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Clone dialog: address, optional folder name and branch; where to clone into is asked by the
     folder picker of the core unless a parent folder is typed. The result is a new tab. -->
<script lang="ts">
  import type { GitDialogProps } from "@tailor-kit/git-ui";

  import { BackendError } from "../commands/backend";
  import type { WorkspaceState } from "./workspace.svelte";

  let { close, props }: GitDialogProps = $props();
  const ws = $derived(props.ws as WorkspaceState);

  // An address from a `repotailor://clone` link fills the field; the user still confirms.
  // svelte-ignore state_referenced_locally
  let url = $state(typeof props.url === "string" ? props.url : "");
  let parent = $state("");
  let name = $state("");
  let branch = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy || url.trim() === "") return;
    busy = true;
    error = null;
    try {
      await ws.clone({
        url: url.trim(),
        ...(parent.trim() && { parent: parent.trim() }),
        ...(name.trim() && { name: name.trim() }),
        ...(branch.trim() && { branch: branch.trim() }),
      });
      close(true);
    } catch (e) {
      error = BackendError.from(e).message;
    } finally {
      busy = false;
    }
  }
</script>

<form onsubmit={submit}>
  <label>
    Address
    <input name="url" placeholder="https://github.com/acme/app.git or git@github.com:acme/app.git" bind:value={url} />
  </label>
  <label>
    Clone into
    <input name="parent" placeholder="Ask for a folder" bind:value={parent} />
  </label>
  <div class="row">
    <label>
      Folder name
      <input name="name" placeholder="From the address" bind:value={name} />
    </label>
    <label>
      Branch
      <input name="branch" placeholder="Default branch" bind:value={branch} />
    </label>
  </div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <footer>
    <button type="button" onclick={() => close()}>Cancel</button>
    <button class="primary" type="submit" disabled={busy || url.trim() === ""}>{busy ? "Cloning…" : "Clone"}</button>
  </footer>
</form>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-4);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-2);
    font-size: var(--rt-text-small);
    color: var(--rt-fg-muted);
    flex: 1;
  }
  input {
    font: inherit;
    color: var(--rt-fg);
    background: var(--rt-bg);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md);
    padding: var(--rt-space-3) var(--rt-space-4);
  }
  .row {
    display: flex;
    gap: var(--rt-space-4);
  }
  .error {
    color: var(--rt-danger);
    margin: 0;
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: var(--rt-space-3);
  }
  .primary {
    background: var(--rt-accent-solid);
    color: var(--rt-accent-solid-fg);
    border: none;
    border-radius: var(--rt-radius-md);
    padding: var(--rt-space-3) var(--rt-space-5);
    font-weight: 600;
  }
  .primary:disabled {
    opacity: 0.5;
  }
</style>

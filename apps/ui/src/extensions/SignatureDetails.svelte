<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The details behind a signature badge (wave 1, strand D): the state in plain words, who signed
     and with which key, and what the user can do. Opened from the badge in the commit details or
     the signatures view; reads the store, so it fills in when the check arrives. -->
<script lang="ts">
  import type { GitDialogProps } from "@tailor-kit/git-ui";
  import { Badge, Button, DialogFooter } from "@tailor-kit/ui";

  import { type SignatureStore, signatureBadge } from "./signing-state.svelte";

  let { close, props }: GitDialogProps = $props();

  const store = $derived(props.store as SignatureStore);
  const repository = $derived(String(props.repository ?? ""));
  const oid = $derived(String(props.oid ?? ""));
  const check = $derived(store.get(repository, oid));
  const badge = $derived(signatureBadge(check));
  const error = $derived(store.errors[repository] ?? null);
  const kind = $derived(check?.kind === "ssh" ? "SSH" : check?.kind === "gpg" ? "GPG" : check?.kind === "x509" ? "X.509" : null);
</script>

<div class="details" data-testid="signature-details" data-state={badge.state}>
  <p class="state">
    <Badge value={badge.label} tone={badge.tone} />
  </p>
  <p>{badge.explanation}</p>
  <dl>
    <dt>Commit</dt>
    <dd class="mono">{oid.slice(0, 12)}</dd>
    {#if kind}
      <dt>Kind</dt>
      <dd>{kind}</dd>
    {/if}
    {#if check?.signer}
      <dt>Signed by</dt>
      <dd data-testid="signature-signer">{check.signer}</dd>
    {/if}
    {#if check?.key}
      <dt>Key</dt>
      <dd class="mono" data-testid="signature-key">{check.key}</dd>
    {/if}
  </dl>
  {#if error && badge.state === "unverified"}
    <p class="muted">Could not check: {error}</p>
  {/if}
</div>
<DialogFooter>
  <Button variant="primary" onclick={() => close()}>Close</Button>
</DialogFooter>

<style>
  .details {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
  }
  .state {
    margin: 0;
  }
  p {
    margin: 0;
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--rt-space-2) var(--rt-space-4);
    margin: 0;
  }
  dt {
    color: var(--rt-fg-muted);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .mono {
    font-family: var(--rt-font-mono);
  }
  .muted {
    color: var(--rt-fg-muted);
  }
</style>

<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Settings › Signing (wave 1, strand D): what can sign on this computer (SSH always; GPG when
     the `gpg` program is installed), the secret keys of `gpg`, and the allowed signers: the file
     `git verify-commit` reads (OpenSSH format) for whose SSH signatures count as valid. Adding
     and removing keeps the previous file as `.bak`. Which key a profile signs with is set in
     the profile. -->
<script lang="ts">
  import { Badge, Banner, Button, Section, TextArea, TextField } from "@tailor-kit/ui";

  import type { Backend } from "../commands/backend";
  import type { AllowedSigner, GpgKey, SigningCapabilities } from "../commands/types";

  let { backend }: { backend: Backend } = $props();

  let caps = $state<SigningCapabilities | null>(null);
  let gpgKeys = $state<GpgKey[]>([]);
  let signers = $state<AllowedSigner[]>([]);
  let error = $state<string | null>(null);
  let principal = $state("");
  let publicKey = $state("");
  let busy = $state(false);

  const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

  async function load() {
    try {
      [caps, gpgKeys, signers] = await Promise.all([backend.signing.capabilities(), backend.signing.gpgKeys(), backend.signing.allowedSigners()]);
      error = null;
    } catch (e) {
      error = message(e);
    }
  }

  $effect(() => {
    void load();
  });

  async function change(run: () => Promise<AllowedSigner[]>) {
    busy = true;
    try {
      signers = await run();
      error = null;
      return true;
    } catch (e) {
      error = message(e);
      return false;
    } finally {
      busy = false;
    }
  }

  async function add(e: SubmitEvent) {
    e.preventDefault();
    if (await change(() => backend.signing.allowSigner({ principal, public_key: publicKey }))) {
      principal = "";
      publicKey = "";
    }
  }

  const short = (key: string) => {
    const [type, data = ""] = key.split(" ");
    return data.length > 24 ? `${type} ${data.slice(0, 12)}…${data.slice(-8)}` : key;
  };
  const date = (unix: number) => new Date(unix * 1000).toLocaleDateString();
</script>

<div class="page" data-testid="settings-signing">
  {#if error}
    <Banner tone="danger" data-testid="signing-error">{error}</Banner>
  {/if}

  <Section title="Signature formats">
    <ul class="formats">
      <li><Badge value="SSH" tone="ok" /> Signs in RepoTailor with your SSH key, from the SSH agent or the key file.</li>
      <li data-testid="signing-gpg">
        {#if caps?.gpg}
          <Badge value="GPG" tone="ok" /> {caps.gpg.program}, version {caps.gpg.version}. Its passphrase is asked by gpg-agent, never by RepoTailor.
        {:else if caps}
          <Badge value="GPG off" tone="warn" /> No gpg program was found: GPG signing is off, SSH signing works. Install GnuPG to sign with GPG.
        {/if}
      </li>
    </ul>
  </Section>

  {#if caps?.gpg}
    <Section title="GPG keys" count={gpgKeys.length}>
      {#if gpgKeys.length === 0}
        <p class="muted">gpg holds no secret key.</p>
      {:else}
        <ul class="list">
          {#each gpgKeys as key (key.fingerprint)}
            <li>
              <span class="mono">{key.fingerprint}</span>
              <span>{key.user_ids.join(", ")}</span>
              {#if key.expires}<span class="muted">expires {date(key.expires)}</span>{/if}
            </li>
          {/each}
        </ul>
      {/if}
    </Section>
  {/if}

  <Section title="Allowed signers" count={signers.length} description={caps ? `Whose SSH signatures count as valid. File: ${caps.allowed_signers_file}` : undefined}>
    {#if signers.length === 0}
      <p class="muted">Nobody yet: SSH signatures show as “signed, not trusted”.</p>
    {:else}
      <ul class="list" data-testid="allowed-signers">
        {#each signers as s (`${s.principal} ${s.public_key}`)}
          <li data-testid="allowed-signer">
            <span>{s.principal}</span>
            <span class="mono" title={s.public_key}>{short(s.public_key)}</span>
            <Button size="sm" variant="ghost" disabled={busy} onclick={() => change(() => backend.signing.removeSigner(s.principal, s.public_key))}>Remove</Button>
          </li>
        {/each}
      </ul>
    {/if}
    <form class="add" onsubmit={add}>
      <TextField label="Email or name" bind:value={principal} placeholder="ada@example.com" />
      <TextArea label="SSH public key" bind:value={publicKey} rows={2} placeholder="ssh-ed25519 AAAA… comment" />
      <div><Button type="submit" variant="primary" disabled={busy || !principal.trim() || !publicKey.trim()}>Allow signer</Button></div>
    </form>
  </Section>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-5);
  }
  .formats,
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
  }
  .list li {
    display: flex;
    align-items: center;
    gap: var(--rt-space-4);
  }
  .add {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
    margin-top: var(--rt-space-4);
  }
  .mono {
    font-family: var(--rt-font-mono);
  }
  .muted {
    color: var(--rt-fg-muted);
  }
</style>

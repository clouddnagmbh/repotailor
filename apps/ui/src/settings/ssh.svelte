<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The SSH settings page (wave 1, strand A, gate point A-8): the keys in ~/.ssh with their
     fingerprints, generate and import, delete through the trash (and restore), the passphrase in
     the keychain, the agent, and known_hosts. Shown by the settings view (strand C) with
     `backend`; also usable as a dialog of `AppState.showDialog` with `props.backend`. -->
<script lang="ts">
  import { Badge, Banner, Button, Checkbox, Section, Select, TextField } from "@tailor-kit/ui";

  import type { Backend } from "../commands/backend";
  import type { KnownHost, SshAgentStatus, SshKey, SshKeyKind } from "../commands/types";

  let {
    backend: given,
    props = {},
  }: {
    backend?: Backend;
    /** As a dialog: `{ backend }`. */
    props?: Record<string, unknown>;
    close?: (result?: unknown) => void;
  } = $props();

  const backend = $derived(given ?? (props.backend as Backend));

  let keys = $state<SshKey[]>([]);
  let agent = $state<SshAgentStatus>({ source: "none", fingerprints: [] });
  let hosts = $state<KnownHost[]>([]);
  /** Deleted in this session: the key as it was, for "Restore". */
  let trash = $state<SshKey[]>([]);
  let error = $state("");
  let notice = $state("");
  let busy = $state(false);

  let name = $state("id_ed25519");
  let kind = $state<string>("ed25519");
  let comment = $state("");
  let passphrase = $state("");
  let remember = $state(true);
  let importPath = $state("");
  /** The key whose passphrase is being entered. */
  let unlocking = $state<string | null>(null);
  let unlockWith = $state("");

  const kinds = [
    { value: "ed25519", label: "Ed25519 (recommended)" },
    { value: "ecdsa", label: "ECDSA P-256" },
    { value: "rsa", label: "RSA 3072" },
  ];

  async function load(): Promise<void> {
    const [k, a, h] = await Promise.all([backend.ssh.keys(), backend.ssh.agent(), backend.ssh.knownHosts()]);
    keys = k;
    agent = a;
    hosts = h;
  }

  /** Runs a change, shows its error in plain words, and reads everything again. */
  async function act(run: () => Promise<unknown>, done?: string): Promise<boolean> {
    busy = true;
    error = "";
    notice = "";
    try {
      await run();
      if (done) notice = done;
      return true;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
      return false;
    } finally {
      busy = false;
      await load().catch((e: unknown) => (error = e instanceof Error ? e.message : String(e)));
    }
  }

  $effect(() => {
    void load().catch((e: unknown) => (error = e instanceof Error ? e.message : String(e)));
  });

  async function generate(): Promise<void> {
    const request = { name: name.trim(), kind: kind as SshKeyKind, comment: comment.trim(), remember, ...(passphrase ? { passphrase } : {}) };
    if (await act(() => backend.ssh.generateKey(request), `Created ${request.name}.`)) {
      passphrase = "";
    }
  }

  async function importKey(): Promise<void> {
    await act(() => backend.ssh.importKey(importPath.trim()), "Imported the key.");
    importPath = "";
  }

  async function remove(key: SshKey): Promise<void> {
    if (await act(() => backend.ssh.deleteKey(key.id), `Moved ${key.name} to the trash.`)) {
      trash = [key, ...trash.filter((k) => k.id !== key.id)];
    }
  }

  async function restore(key: SshKey): Promise<void> {
    if (await act(() => backend.ssh.restoreKey(key.id), `Restored ${key.name}.`)) {
      trash = trash.filter((k) => k.id !== key.id);
    }
  }

  async function savePassphrase(key: SshKey): Promise<void> {
    if (await act(() => backend.ssh.setPassphrase(key.id, unlockWith), `The passphrase of ${key.name} is in the keychain.`)) {
      unlocking = null;
    }
    unlockWith = "";
  }

  async function copy(text: string): Promise<void> {
    await act(() => navigator.clipboard.writeText(text), "Copied the public key.");
  }

  const kindLabel: Record<SshKeyKind, string> = { ed25519: "Ed25519", ecdsa: "ECDSA", rsa: "RSA" };
  const agentLabel = $derived(
    agent.source === "none"
      ? "No agent is running."
      : `${agent.source === "pageant" ? "Pageant" : "OpenSSH agent"} with ${agent.fingerprints.length} ${agent.fingerprints.length === 1 ? "key" : "keys"}.`,
  );
</script>

<div class="ssh" data-testid="ssh-settings">
  {#if error}<Banner tone="danger" dismissible ondismiss={() => (error = "")}><span data-testid="ssh-error">{error}</span></Banner>{/if}
  {#if notice}<Banner tone="ok" dismissible ondismiss={() => (notice = "")}><span data-testid="ssh-notice">{notice}</span></Banner>{/if}

  <Section title="Keys" description="The private keys in ~/.ssh. Passphrases are kept in the keychain, never in a file." count={keys.length}>
    {#if keys.length === 0}
      <p class="muted" data-testid="ssh-no-keys">No keys yet. Create one below or import an existing key.</p>
    {:else}
      <ul class="list">
        {#each keys as key (key.id)}
          <li data-testid="ssh-key" data-name={key.name}>
            <div class="row">
              <strong>{key.name}</strong>
              <Badge kind="label" value={kindLabel[key.kind]} />
              {#if key.in_agent}<Badge kind="status" tone="ok" value="in agent" />{/if}
              {#if key.encrypted}
                <Badge kind="status" tone={key.passphrase_saved ? "ok" : "warn"} value={key.passphrase_saved ? "passphrase saved" : "passphrase needed"} />
              {/if}
            </div>
            <code class="fp" data-testid="ssh-key-fingerprint">{key.id}</code>
            {#if key.comment}<span class="muted">{key.comment}</span>{/if}
            <div class="row actions">
              <Button size="sm" variant="secondary" onclick={() => copy(key.public_key)}>Copy public key</Button>
              {#if key.encrypted && !key.passphrase_saved}
                <Button size="sm" variant="secondary" data-testid="ssh-key-unlock" onclick={() => (unlocking = key.id)}>Enter passphrase</Button>
              {:else if key.encrypted}
                <Button size="sm" variant="ghost" onclick={() => act(() => backend.ssh.forgetPassphrase(key.id), "Removed the passphrase from the keychain.")}>Forget passphrase</Button>
              {/if}
              <Button size="sm" variant="danger" data-testid="ssh-key-delete" disabled={busy} onclick={() => remove(key)}>Move to trash</Button>
            </div>
            {#if unlocking === key.id}
              <form class="row" onsubmit={(e) => (e.preventDefault(), savePassphrase(key))}>
                <TextField size="sm" type="password" label="Passphrase" bind:value={unlockWith} autocomplete="off" />
                <Button size="sm" type="submit" variant="primary" disabled={busy || unlockWith === ""}>Save in keychain</Button>
                <Button size="sm" variant="ghost" onclick={() => ((unlocking = null), (unlockWith = ""))}>Cancel</Button>
              </form>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </Section>

  {#if trash.length > 0}
    <Section title="Trash" description="Deleted keys are kept in RepoTailor's trash folder until you restore them.">
      <ul class="list">
        {#each trash as key (key.id)}
          <li data-testid="ssh-trash-key" data-name={key.name}>
            <div class="row">
              <strong>{key.name}</strong>
              <code class="fp">{key.id}</code>
              <Button size="sm" variant="secondary" data-testid="ssh-key-restore" disabled={busy} onclick={() => restore(key)}>Restore</Button>
            </div>
          </li>
        {/each}
      </ul>
    </Section>
  {/if}

  <Section title="Create a key">
    <form class="form" data-testid="ssh-generate" onsubmit={(e) => (e.preventDefault(), generate())}>
      <TextField label="File name in ~/.ssh" bind:value={name} mono data-testid="ssh-generate-name" />
      <Select label="Type" options={kinds} bind:value={kind} />
      <TextField label="Comment" bind:value={comment} placeholder="you@laptop" />
      <TextField label="Passphrase (optional)" type="password" bind:value={passphrase} autocomplete="new-password" />
      {#if passphrase}<Checkbox label="Keep the passphrase in the keychain" bind:checked={remember} />{/if}
      <div><Button type="submit" variant="primary" disabled={busy || name.trim() === ""} data-testid="ssh-generate-submit">Create key</Button></div>
    </form>
  </Section>

  <Section title="Import a key" description="Copies a private key file into ~/.ssh. Leave the path empty to choose the file.">
    <form class="row" data-testid="ssh-import" onsubmit={(e) => (e.preventDefault(), importKey())}>
      <TextField label="Path" bind:value={importPath} mono placeholder="choose a file" data-testid="ssh-import-path" />
      <Button type="submit" variant="secondary" disabled={busy} data-testid="ssh-import-submit">Import</Button>
    </form>
  </Section>

  <Section title="Agent">
    <p data-testid="ssh-agent">{agentLabel}</p>
    {#if agent.fingerprints.length > 0}
      <ul class="plain">
        {#each agent.fingerprints as fp (fp)}<li><code class="fp">{fp}</code></li>{/each}
      </ul>
    {/if}
  </Section>

  <Section title="Known hosts" description="Servers whose host key you trusted (~/.ssh/known_hosts). Removing one keeps its line in the trash." count={hosts.length}>
    {#if hosts.length === 0}
      <p class="muted">No known hosts.</p>
    {:else}
      <ul class="list">
        {#each hosts as host (`${host.host}|${host.fingerprint}`)}
          <li data-testid="ssh-known-host" data-host={host.host}>
            <div class="row">
              <strong>{host.hashed ? "(hashed name)" : host.host}</strong>
              <span class="muted">{host.key_type}</span>
              <code class="fp">{host.fingerprint}</code>
              {#if !host.hashed}
                <Button size="sm" variant="ghost" disabled={busy} onclick={() => act(() => backend.ssh.removeKnownHost(host.host), `Removed ${host.host}.`)}>Remove</Button>
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </Section>
</div>

<style>
  .ssh {
    display: grid;
    gap: var(--rt-space-4);
    max-width: 760px;
  }
  .list,
  .plain {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: var(--rt-space-3);
  }
  .list > li {
    display: grid;
    gap: var(--rt-space-1);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--rt-space-2);
  }
  .actions {
    margin-top: var(--rt-space-1);
  }
  .form {
    display: grid;
    gap: var(--rt-space-3);
    max-width: 420px;
  }
  .fp {
    font-family: var(--rt-font-mono);
    font-size: 0.85em;
    word-break: break-all;
  }
  .muted {
    color: var(--rt-fg-muted);
  }
</style>

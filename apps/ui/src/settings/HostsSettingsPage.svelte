<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Git hosts for pull requests: the public ones (GitHub, GitLab, Bitbucket Cloud, Azure DevOps
     Services, Codeberg) need no entry; self-hosted ones (GitHub Enterprise, GitLab, Bitbucket Data
     Center, Azure DevOps Server, Gitea, Forgejo) are listed here, per device. Tokens go straight
     into the system keychain and are never shown again. -->
<script lang="ts">
  import { BackendError, type Backend } from "../commands/backend";
  import type { DetectedHost, HostConfig, HostKind } from "../commands/types";
  import { notifyHostsChanged } from "./hosts-changed";

  let { backend }: { backend: Backend } = $props();

  const KINDS: { value: HostKind; label: string; api: string }[] = [
    { value: "gitea", label: "Gitea / Forgejo", api: "https://git.example.com/api/v1" },
    { value: "bitbucket", label: "Bitbucket Data Center", api: "https://bitbucket.example.com/rest/api/1.0" },
    { value: "azure", label: "Azure DevOps Server", api: "https://tfs.example.com/tfs/Main" },
    { value: "github", label: "GitHub Enterprise", api: "https://git.example.com/api/v3" },
    { value: "gitlab", label: "GitLab (self-managed)", api: "https://gitlab.example.com/api/v4" },
  ];
  const label = (k: HostKind) => KINDS.find((x) => x.value === k)?.label ?? k;

  let hosts = $state<HostConfig[]>([]);
  let detected = $state<DetectedHost | null>(null);
  let tokens = $state<Record<string, boolean>>({});
  let drafts = $state<Record<string, string>>({});
  let error = $state<string | null>(null);

  let host = $state("");
  let kind = $state<HostKind>("gitea");
  let api = $state("");
  const placeholder = $derived(KINDS.find((x) => x.value === kind)?.api ?? "");

  const fail = (e: unknown) => (error = BackendError.from(e).message);

  async function refresh(list?: HostConfig[]) {
    hosts = list ?? (await backend.hosts.list());
    detected = await backend.hosts.detect().catch(() => null);
    const names = new Set(hosts.map((h) => h.host));
    if (detected) names.add(detected.host);
    const next: Record<string, boolean> = {};
    for (const name of names) next[name] = await backend.review.hasToken(name).catch(() => false);
    tokens = next;
    notifyHostsChanged();
  }

  $effect(() => {
    void refresh().catch(fail);
  });

  async function add(event: SubmitEvent) {
    event.preventDefault();
    error = null;
    try {
      const list = await backend.hosts.save({ host, kind, api: api || placeholder });
      host = "";
      api = "";
      await refresh(list);
    } catch (e) {
      fail(e);
    }
  }

  async function remove(name: string) {
    error = null;
    try {
      await refresh(await backend.hosts.remove(name));
    } catch (e) {
      fail(e);
    }
  }

  async function saveToken(name: string) {
    const value = drafts[name]?.trim();
    if (!value) return;
    error = null;
    try {
      await backend.review.setToken(name, value);
      drafts[name] = "";
      tokens[name] = true;
    } catch (e) {
      fail(e);
    }
  }

  async function forgetToken(name: string) {
    error = null;
    try {
      await backend.review.deleteToken(name);
      tokens[name] = false;
    } catch (e) {
      fail(e);
    }
  }
</script>

{#snippet tokenRow(name: string)}
  <div class="token">
    <input
      type="password"
      autocomplete="off"
      placeholder={tokens[name] ? "Token stored; enter a new one to replace it" : "Access token"}
      aria-label={`Access token for ${name}`}
      bind:value={drafts[name]}
    />
    <button type="button" onclick={() => saveToken(name)} disabled={!drafts[name]?.trim()}>Save token</button>
    {#if tokens[name]}
      <button type="button" onclick={() => forgetToken(name)}>Forget token</button>
    {/if}
  </div>
{/snippet}

<section aria-labelledby="hosts-title" data-testid="hosts-page">
  <h2 id="hosts-title">Git hosts</h2>
  <p class="hint">
    GitHub, GitLab, Bitbucket Cloud, Azure DevOps Services and Codeberg are known without an entry. Add your own
    server here to open pull requests on it. Tokens are kept in the system keychain only; the list holds no secret.
  </p>

  {#if detected}
    <div class="card" data-testid="hosts-detected">
      <strong>This repository: {detected.host}</strong>
      <span class="hint">{label(detected.kind)}, {detected.project}</span>
      {@render tokenRow(detected.host)}
    </div>
  {/if}

  <ul class="list" aria-label="Your Git hosts">
    {#each hosts as h (h.host)}
      <li class="card" data-testid={`host-${h.host}`}>
        <div class="head">
          <strong>{h.host}</strong>
          <span class="hint">{label(h.kind)} - {h.api}</span>
          <button type="button" onclick={() => remove(h.host)} aria-label={`Remove ${h.host}`}>Remove</button>
        </div>
        {@render tokenRow(h.host)}
      </li>
    {:else}
      <li class="hint">No self-hosted hosts yet.</li>
    {/each}
  </ul>

  <form class="add" onsubmit={add} aria-label="Add a Git host">
    <label>
      Host
      <input bind:value={host} placeholder="git.example.com" />
    </label>
    <label>
      Kind
      <select bind:value={kind}>
        {#each KINDS as k (k.value)}<option value={k.value}>{k.label}</option>{/each}
      </select>
    </label>
    <label>
      API address
      <input bind:value={api} {placeholder} />
    </label>
    <button type="submit" disabled={!host.trim()}>Add host</button>
  </form>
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
  .hint {
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
    margin: 0;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-2);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md);
    padding: var(--rt-space-3) var(--rt-space-4);
  }
  .head {
    display: flex;
    gap: var(--rt-space-3);
    align-items: baseline;
    flex-wrap: wrap;
  }
  .head button {
    margin-left: auto;
  }
  .token,
  .add {
    display: flex;
    gap: var(--rt-space-3);
    align-items: flex-end;
    flex-wrap: wrap;
  }
  .add label {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-2);
    font-size: var(--rt-text-small);
    color: var(--rt-fg-muted);
  }
  input,
  select {
    font: inherit;
    color: var(--rt-fg);
    background: var(--rt-bg);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md);
    padding: var(--rt-space-3) var(--rt-space-4);
  }
  .token input {
    flex: 1;
    min-width: 200px;
  }
  .error {
    color: var(--rt-danger);
    margin: 0;
  }
</style>

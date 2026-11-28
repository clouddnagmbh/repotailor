<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Strand E: identities with rules. A profile is who commits, which SSH key it connects with and
     how it signs; rules choose it per folder or remote. The file is the app's own
     (`profiles.json`); the Git configuration is never written. -->
<script lang="ts">
  import { Button, Checkbox, Select, TextField } from "@tailor-kit/ui";

  import type { Backend } from "../commands/backend";
  import type { Profile, ProfileList, ProfileRule } from "../commands/types";

  let { backend }: { backend: Backend } = $props();

  let list = $state<ProfileList>({ profiles: [] });
  let error = $state<string | null>(null);
  let loaded = $state(false);

  /** The form: a profile being added or edited. */
  let editing = $state(false);
  let isNew = $state(true);
  /** Data of add-ons on the profile being edited: handed back unchanged on save. */
  let extensions: Record<string, unknown> | undefined;
  let id = $state("");
  let name = $state("");
  let idName = $state("");
  let idEmail = $state("");
  let sshKey = $state("");
  let signFormat = $state("");
  let signKey = $state("");
  let signAll = $state(false);
  let rules = $state<{ kind: "folder" | "remote"; path: string; host: string; owner: string }[]>([]);

  async function run(f: () => Promise<ProfileList>): Promise<boolean> {
    error = null;
    try {
      list = await f();
      return true;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
      return false;
    }
  }

  $effect(() => {
    void run(() => backend.profiles.list()).then(() => (loaded = true));
  });

  function edit(p: Profile | null) {
    editing = true;
    isNew = p === null;
    extensions = p?.extensions;
    id = p?.id ?? "";
    name = p?.name ?? "";
    idName = p?.identity.name ?? "";
    idEmail = p?.identity.email ?? "";
    sshKey = p?.ssh_key ?? "";
    signFormat = p?.signing?.format ?? "";
    signKey = p?.signing?.key ?? "";
    signAll = p?.signing?.sign_commits ?? false;
    rules = (p?.rules ?? []).map((r) =>
      r.kind === "folder"
        ? { kind: "folder", path: r.path, host: "", owner: "" }
        : { kind: "remote", path: "", host: r.host, owner: r.owner ?? "" },
    );
  }

  const slug = (s: string) => s.trim().toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");

  async function save() {
    const profile: Profile = {
      id: isNew ? slug(name) || slug(idName) : id,
      name,
      identity: { name: idName, email: idEmail },
      rules: rules.map(
        (r): ProfileRule =>
          r.kind === "folder"
            ? { kind: "folder", path: r.path }
            : r.owner.trim()
              ? { kind: "remote", host: r.host, owner: r.owner }
              : { kind: "remote", host: r.host },
      ),
    };
    if (extensions && Object.keys(extensions).length > 0) profile.extensions = extensions;
    if (sshKey.trim()) profile.ssh_key = sshKey.trim();
    if (signFormat === "ssh" || signFormat === "gpg") {
      profile.signing = { format: signFormat, key: signKey, sign_commits: signAll };
    }
    if (await run(() => backend.profiles.save(profile))) editing = false;
  }

  const rulesText = (p: Profile) =>
    p.rules.map((r) => (r.kind === "folder" ? r.path : r.owner ? `${r.host}/${r.owner}` : r.host)).join(", ");
</script>

<section class="profiles" data-testid="profiles-page">
  <p class="lead">
    A profile is who commits. The right one is chosen for each repository by its rules; nothing is
    written to your Git configuration.
  </p>
  {#if error}<p class="error" role="alert" data-testid="profiles-error">{error}</p>{/if}

  {#if loaded && list.profiles.length === 0 && !editing}
    <p data-testid="profiles-empty">No profiles yet. Commits use your Git configuration.</p>
  {/if}

  <ul class="list">
    {#each list.profiles as p (p.id)}
      <li data-testid="profile-row" data-profile={p.id}>
        <div class="who">
          <strong>{p.name}</strong>
          {#if list.default_id === p.id}<span class="badge" data-testid="profile-default">default</span>{/if}
          <span class="muted">{p.identity.name} &lt;{p.identity.email}&gt;</span>
          {#if p.rules.length > 0}<span class="muted">Rules: {rulesText(p)}</span>{/if}
        </div>
        <div class="buttons">
          {#if list.default_id !== p.id}
            <Button size="sm" variant="ghost" onclick={() => run(() => backend.profiles.setDefault(p.id))}>Make default</Button>
          {:else}
            <Button size="sm" variant="ghost" onclick={() => run(() => backend.profiles.setDefault(null))}>No default</Button>
          {/if}
          <Button size="sm" variant="ghost" data-testid="profile-edit" onclick={() => edit(p)}>Edit</Button>
          <Button size="sm" variant="ghost" data-testid="profile-delete" onclick={() => run(() => backend.profiles.delete(p.id))}>Delete</Button>
        </div>
      </li>
    {/each}
  </ul>

  {#if !editing}
    <Button variant="primary" data-testid="profile-add" onclick={() => edit(null)}>Add profile</Button>
  {:else}
    <form
      class="form"
      data-testid="profile-form"
      onsubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <TextField label="Profile name" data-testid="profile-name" bind:value={name} />
      <TextField label="Commit name" data-testid="profile-identity-name" autocomplete="name" bind:value={idName} />
      <TextField label="Commit email" data-testid="profile-identity-email" type="email" autocomplete="email" bind:value={idEmail} />
      <TextField label="SSH key fingerprint (optional)" data-testid="profile-ssh-key" bind:value={sshKey} />
      <Select
        label="Signing"
        bind:value={signFormat}
        options={[
          { value: "", label: "Do not sign" },
          { value: "ssh", label: "SSH key" },
          { value: "gpg", label: "GPG key" },
        ]}
      />
      {#if signFormat}
        <TextField label="Signing key" bind:value={signKey} />
        <Checkbox label="Sign every commit" bind:checked={signAll} />
      {/if}

      <fieldset>
        <legend>Use this profile when</legend>
        {#each rules as r, i (i)}
          <div class="rule" data-testid="profile-rule">
            <Select
              label="Rule"
              bind:value={r.kind}
              options={[
                { value: "folder", label: "the folder is inside" },
                { value: "remote", label: "a remote is on" },
              ]}
            />
            {#if r.kind === "folder"}
              <TextField label="Folder" data-testid="rule-path" placeholder="~/work" bind:value={r.path} />
            {:else}
              <TextField label="Host" data-testid="rule-host" placeholder="github.com" bind:value={r.host} />
              <TextField label="Owner (optional)" data-testid="rule-owner" placeholder="acme" bind:value={r.owner} />
            {/if}
            <Button size="sm" variant="ghost" type="button" onclick={() => (rules = rules.filter((_, j) => j !== i))}>Remove rule</Button>
          </div>
        {/each}
        <Button size="sm" variant="ghost" type="button" data-testid="rule-add" onclick={() => (rules = [...rules, { kind: "folder", path: "", host: "", owner: "" }])}>
          Add rule
        </Button>
      </fieldset>

      <div class="buttons">
        <Button variant="ghost" type="button" onclick={() => (editing = false)}>Cancel</Button>
        <Button variant="primary" type="submit" data-testid="profile-save">Save profile</Button>
      </div>
    </form>
  {/if}
</section>

<style>
  .profiles {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-4);
    padding: var(--rt-space-4);
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-2);
  }
  li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--rt-space-3);
    padding: var(--rt-space-3);
    border: 1px solid var(--rt-border, #ddd);
    border-radius: var(--rt-radius-md);
  }
  .who {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .muted,
  .lead {
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
  }
  .buttons {
    display: flex;
    gap: var(--rt-space-2);
    justify-content: flex-end;
  }
  .form,
  .rule {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
  }
  fieldset {
    border: 1px solid var(--rt-border, #ddd);
    border-radius: var(--rt-radius-md);
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
    padding: var(--rt-space-3);
  }
  .badge {
    font: var(--rt-font-small);
    margin-left: var(--rt-space-2);
  }
  .error {
    color: var(--rt-danger, #b00020);
  }
</style>

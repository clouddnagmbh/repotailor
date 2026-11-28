<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The commit box under the file list: the message (with the place of the ✨ button, the `assist` slot
     of the `commit-box` region), "Amend", who commits as a small grey line, and one main button
     "Commit 3 files" with "& Push" next to it. ⌘/Ctrl+Enter in the message commits; outside it the
     same keys (`commitShortcut`) go to the message, so a commit is two keys. -->
<script lang="ts">
  import { extensionCommitFormActions, getGitExtensions, getGitHost, ExtensionActions } from "@tailor-kit/git-ui";
  import SecretFindings from "@tailor-kit/git-ui/SecretFindings.svelte";
  import { Banner, Button, Card, Checkbox, SplitButton, TextArea, TextField } from "@tailor-kit/ui";

  import type { AppState } from "../state/app.svelte";
  import type { ChangesState } from "./changes.svelte";
  import { commitLabel } from "./model";

  let { app, state: s }: { app: AppState; state: ChangesState } = $props();

  const host = getGitHost();
  const extensions = getGitExtensions();
  let field = $state<HTMLTextAreaElement>();

  // A message an add-on offered (`AppState.setCommitDraft`): taken once, into an empty field.
  $effect(() => {
    if (!app.commitDraft) return;
    const text = app.takeCommitDraft();
    if (text !== null && s.message.trim() === "") s.message = text;
  });

  const target = $derived({
    repository: app.activeTab?.id ?? "",
    message: { get: () => s.message, set: (text: string) => (s.message = text) },
    paths: s.paths,
    staged: false,
  });
  // Every helper sits in the one menu next to "Amend" (the ✨ slot is where a suggestion goes).
  const actions = $derived(extensionCommitFormActions(extensions, target).map((a) => ({ ...a, action: { ...a.action, inline: false } })));
  const whoAction = $derived(actions.find((a) => a.key.endsWith("/who-commits")));
  const menuActions = $derived(actions.filter((a) => a !== whoAction));

  // The place of the ✨ button (strand F fills it). Nothing is drawn while no one registered.
  let version = $state(0);
  $effect(() => app.regions.subscribe(() => version++));
  const assist = $derived.by(() => {
    void version;
    return app.regions.entries("commit-box", app).filter((e) => e.slot === "assist");
  });

  const label = $derived(commitLabel(s.count, s.amend));
  const pushLabel = $derived(s.copy?.upstream ? "Commit & push" : "Commit & publish");
  const submit = (push = false) => void s.commit(push);

  function onkeydown(e: KeyboardEvent): void {
    if (e.key === "Enter" && (e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey) {
      e.preventDefault();
      if (s.canCommit) submit();
    }
  }

  const sources = $derived(host.backend.kind === "tauri" ? "in the system keychain" : "in memory");
</script>

<div class="box" data-testid="commit-box">
  {#if s.credentials}
    <form
      data-testid="git-credentials"
      aria-label="Credentials for {s.credentials.host}"
      onsubmit={(e) => {
        e.preventDefault();
        void s.saveCredentials();
      }}
    >
      <Card padding="sm" icon="key" title="Sign in to {s.credentials.host}" description="A username and password, or an access token.">
        <div class="stack">
          <TextField label="Username" data-testid="git-cred-username" autocomplete="username" bind:value={s.credentials.user} />
          <TextField label="Password or token" data-testid="git-cred-password" type="password" autocomplete="current-password" bind:value={s.credentials.password} />
          <p class="hint">Stored on this device ({sources}), never in the repository.</p>
        </div>
        {#snippet footer()}
          <Button size="sm" variant="ghost" type="button" data-testid="git-cred-cancel" onclick={() => s.cancelPrompts()}>Cancel</Button>
          <Button size="sm" variant="primary" type="submit" data-testid="git-cred-save" disabled={!s.credentials?.user || !s.credentials?.password}>Save and retry</Button>
        {/snippet}
      </Card>
    </form>
  {/if}

  {#if s.identity}
    <form
      data-testid="git-identity"
      aria-label="Author for commits"
      novalidate
      onsubmit={(e) => {
        e.preventDefault();
        void s.saveIdentity();
      }}
    >
      <Card padding="sm" icon="user" title="Who is committing?" description="Name and email go into every commit.">
        <div class="stack">
          <TextField label="Name" data-testid="git-identity-name" autocomplete="name" bind:value={s.identity.name} />
          <TextField label="Email" data-testid="git-identity-email" type="email" autocomplete="email" bind:value={s.identity.email} />
        </div>
        {#snippet footer()}
          <Button size="sm" variant="ghost" type="button" onclick={() => s.cancelPrompts()}>Cancel</Button>
          <Button size="sm" variant="primary" type="submit" data-testid="git-identity-save">Save</Button>
        {/snippet}
      </Card>
    </form>
  {/if}

  <form
    onsubmit={(e) => {
      e.preventDefault();
      if (s.canCommit) submit();
    }}
  >
    <div class="message">
      <TextArea
        data-testid="git-message"
        aria-label="Commit message"
        placeholder={s.amend ? "The new message of the last commit" : "Describe what changed"}
        rows={3}
        bind:value={s.message}
        bind:element={field}
        {onkeydown}
      />
      {#if assist.length > 0}
        <div class="assist" data-testid="commit-assist">
          {#each assist as item (item.id)}
            <item.component {app} message={target.message} paths={s.paths} />
          {/each}
        </div>
      {/if}
    </div>

    <div class="options">
      <Checkbox
        label="Amend"
        data-testid="git-amend"
        checked={s.amend}
        disabled={s.busy !== null || s.merging}
        onchange={(e: Event) => void s.setAmend((e.currentTarget as HTMLInputElement).checked)}
      />
      {#if s.amend}<span class="hint" data-testid="git-amend-note">Replaces the last commit; Undo brings it back.</span>{/if}
      <span class="grow"></span>
      {#if menuActions.length > 0}
        <span data-testid="git-form-actions"><ExtensionActions actions={menuActions} label="Commit message actions" size="sm" variant="ghost" /></span>
      {/if}
    </div>

    <p class="who" data-testid="commit-identity">
      {#if s.who}
        {#if whoAction}
          <button type="button" class="link" onclick={() => void whoAction.action.run()} title="Commit as someone else">as {s.who}</button>
        {:else}
          as {s.who}
        {/if}
      {:else}
        No name and email set yet: you are asked when you commit.
      {/if}
    </p>

    <div class="commit-button">
      <SplitButton
        variant="primary"
        icon="commit"
        data-testid="git-commit"
        disabled={!s.canCommit}
        loading={s.busy === "commit"}
        title={s.problem ?? "Commit (⌘/Ctrl+Enter in the message)"}
        menuLabel="More commit options"
        items={[
          {
            id: "push",
            label: pushLabel,
            icon: "push",
            disabled: !s.canCommit || !s.copy?.branch || s.amend,
            run: () => submit(true),
          },
        ]}
        onclick={() => s.canCommit && submit()}>{label}</SplitButton
      >
    </div>
  </form>

  {#if s.error}
    <div data-testid="git-error"><Banner tone="danger" dismissible dismissLabel="Dismiss" ondismiss={() => (s.error = null)}>{s.error}</Banner></div>
  {/if}
  {#if s.result}
    <div data-testid="git-result"><Banner tone="ok" dismissible dismissLabel="Dismiss" ondismiss={() => (s.result = null)}>{s.result}</Banner></div>
  {/if}
  {#if s.findings.length > 0}<SecretFindings findings={s.findings} />{/if}
</div>

<style>
  .box {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-4);
    padding: var(--rt-space-5);
    border-top: 1px solid var(--rt-border);
    background: var(--rt-surface-2);
  }
  form {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-4);
  }
  .message {
    position: relative;
  }
  .assist {
    position: absolute;
    top: var(--rt-space-3);
    right: var(--rt-space-3);
    display: flex;
    gap: var(--rt-space-2);
  }
  .options {
    display: flex;
    align-items: center;
    gap: var(--rt-space-4);
    min-height: 28px;
  }
  .grow {
    flex: 1;
  }
  .who {
    margin: 0;
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
  }
  .link {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
    text-decoration: underline dotted;
    text-underline-offset: 2px;
  }
  .link:hover {
    color: var(--rt-fg);
  }
  .hint {
    margin: 0;
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
  }
  .stack {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-4);
  }
  .commit-button :global(.rt-split) {
    width: 100%;
  }
</style>

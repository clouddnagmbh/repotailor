<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 8, strand A: the "Details" tab of the inspector. It follows what is selected: a commit
     (message, who and when, parents, signature), a file (where it is, history and blame in one
     click) or a branch or tag (where it points, how far it is from its upstream). What the
     extensions offer on that thing is one menu away. Reads only. -->
<script lang="ts">
  import { ExtensionGitActions, getGitHost, getGitViews, relativeTime } from "@tailor-kit/git-ui";
  import type { GitCommitDetails, GitRef } from "@tailor-kit/git-ui/types";
  import { Badge, Button, Icon } from "@tailor-kit/ui";
  import { untrack } from "svelte";

  import { BackendError } from "../commands/backend";
  import type { AppState } from "../state/app.svelte";
  import EmptyState from "./EmptyState.svelte";
  import type { WorkspaceState } from "./workspace.svelte";

  let { app, ws }: { app: AppState; ws: WorkspaceState } = $props();

  const host = getGitHost();
  const views = getGitViews();
  const sel = $derived(app.selection);
  const repository = $derived(app.activeTab?.id ?? "");
  const ref = $derived<GitRef | undefined>(sel.ref ? ws.refs.find((r) => r.full === sel.ref) : undefined);

  let commit = $state<GitCommitDetails | null>(null);
  let failure = $state<string | null>(null);
  let copied = $state(false);

  // Read the commit the selection names (a branch or tag: the commit it points at).
  $effect(() => {
    const rev = sel.commit ?? (ref ? ref.target : undefined);
    commit = null;
    failure = null;
    if (!rev) return;
    let live = true;
    untrack(() =>
      host.backend.git.commitInfo(rev).then(
        (c) => live && (commit = c),
        (e) => live && (failure = BackendError.from(e).message),
      ),
    );
    return () => {
      live = false;
    };
  });

  const subject = $derived(commit?.message.split("\n")[0] ?? "");
  const body = $derived((commit?.message.split("\n").slice(1).join("\n") ?? "").trim());
  const short = (oid: string) => oid.slice(0, 7);

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch {
      // No clipboard permission: nothing to confirm.
    }
  }
</script>

<div class="details" data-testid="inspector-details">
  {#if !sel.commit && !sel.path && !sel.ref}
    <EmptyState icon="info" title="Nothing selected" text="Select a commit, a file or a branch to see its details here." compact={false} testid="inspector-empty" />
  {:else}
    {#if sel.ref}
      <header>
        <Icon name={ref?.kind === "tag" ? "tag" : "branch"} />
        <h3>{ref?.name ?? sel.ref}</h3>
        {#if ref?.current}<Badge value="current" tone="ok" />{/if}
      </header>
      {#if ref && ref.kind === "local"}
        <dl>
          {#if ref.upstream}
            <dt>Upstream</dt>
            <dd><code>{ref.upstream}</code></dd>
            <dt>Compared to it</dt>
            <dd data-testid="inspector-ahead-behind">{ref.ahead} to push, {ref.behind} to pull</dd>
          {:else}
            <dt>Upstream</dt>
            <dd class="muted">none, not published</dd>
          {/if}
        </dl>
      {/if}
    {/if}

    {#if sel.path}
      <header>
        <Icon name="file-text" />
        <h3 class="path">{sel.path.split("/").filter(Boolean).pop() ?? sel.path}</h3>
      </header>
      <p class="muted mono" data-testid="inspector-path">{sel.path}</p>
      <div class="buttons">
        <Button size="sm" variant="secondary" icon="history" onclick={() => views.open({ kind: "file-history", path: sel.path! })}>History</Button>
        <Button size="sm" variant="secondary" icon="user" onclick={() => views.open({ kind: "blame", path: sel.path! })}>Blame</Button>
      </div>
    {/if}

    {#if commit}
      <section aria-label="Commit">
        <h3 class="subject" data-testid="inspector-subject">{subject}</h3>
        {#if body}<pre class="body">{body}</pre>{/if}
        <dl>
          <dt>Author</dt>
          <dd>{commit.author.name} <span class="muted">· {relativeTime(commit.author.time)}</span></dd>
          {#if commit.committer.name !== commit.author.name || commit.committer.time !== commit.author.time}
            <dt>Committer</dt>
            <dd>{commit.committer.name} <span class="muted">· {relativeTime(commit.committer.time)}</span></dd>
          {/if}
          <dt>Commit</dt>
          <dd>
            <button class="oid" title="Copy the full id" onclick={() => copy(commit!.oid)}>
              <code>{short(commit.oid)}</code> <Icon name={copied ? "check" : "copy"} size="sm" />
            </button>
            {#if commit.signed}<Badge value="signed" tone="ok" />{/if}
          </dd>
          {#if commit.parents.length > 0}
            <dt>{commit.parents.length === 1 ? "Parent" : "Parents"}</dt>
            <dd>{#each commit.parents as p, i (p)}{#if i > 0}, {/if}<button class="oid" onclick={() => app.select({ commit: p })}><code>{short(p)}</code></button>{/each}</dd>
          {/if}
        </dl>
        <div class="buttons">
          <Button size="sm" variant="secondary" icon="graph" onclick={() => views.open({ kind: "graph", select: commit!.oid })}>Show in history</Button>
        </div>
      </section>
    {:else if failure}
      <p class="error" role="alert">{failure}</p>
    {/if}

    {#if repository}
      <div class="actions">
        {#if sel.commit}
          <ExtensionGitActions target={{ kind: "commit", repository, commit: sel.commit }} label="Commit actions" />
        {:else if sel.ref}
          <ExtensionGitActions target={{ kind: "ref", repository, ref: sel.ref }} label="Branch actions" />
        {:else if sel.path}
          <ExtensionGitActions target={{ kind: "file", repository, path: sel.path }} label="File actions" />
        {/if}
      </div>
    {/if}
  {/if}
</div>

<style>
  .details {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-5);
    padding: var(--rt-space-6);
  }
  header {
    display: flex;
    align-items: center;
    gap: var(--rt-space-4);
    min-width: 0;
  }
  header :global(svg) {
    color: var(--rt-fg-muted);
    flex: none;
  }
  h3 {
    margin: 0;
    font: var(--rt-font-title);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  h3.subject {
    white-space: normal;
    font: var(--rt-font-title);
    margin-bottom: var(--rt-space-3);
  }
  .body {
    margin: 0 0 var(--rt-space-5);
    font: var(--rt-font-body);
    color: var(--rt-fg-muted);
    white-space: pre-wrap;
    word-break: break-word;
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--rt-space-3) var(--rt-space-5);
    margin: 0;
    font: var(--rt-font-body);
  }
  dt {
    color: var(--rt-fg-muted);
  }
  dd {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .muted {
    color: var(--rt-fg-muted);
  }
  .mono,
  code {
    font-family: var(--rt-font-mono);
    font-size: var(--rt-text-small);
  }
  .mono {
    margin: 0;
    word-break: break-all;
  }
  .oid {
    display: inline-flex;
    align-items: center;
    gap: var(--rt-space-2);
    padding: 0 var(--rt-space-2);
    border: none;
    border-radius: var(--rt-radius-sm);
    background: var(--rt-surface-sunken);
    color: var(--rt-fg);
    cursor: pointer;
  }
  .oid:hover {
    background: var(--rt-bg-hover);
  }
  .buttons,
  .actions {
    display: flex;
    gap: var(--rt-space-4);
    flex-wrap: wrap;
  }
  .error {
    margin: 0;
    color: var(--rt-danger);
    font: var(--rt-font-small);
  }
</style>

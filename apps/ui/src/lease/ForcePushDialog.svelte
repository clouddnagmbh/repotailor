<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 3, strand B: "Force push with lease…". Shows the plan first: the commits that go away on the server, the
     lease (the tip of the remote branch as last fetched: the push only goes through while the server still has it),
     the backup ref that keeps them, and why it is blocked (protected, someone pushed in the meantime). Then pushes;
     ⌘/Ctrl+Z takes it back with a lease. -->
<script lang="ts">
  import type { GitDialogProps } from "@tailor-kit/git-ui";
  import { Button } from "@tailor-kit/ui";

  import { BackendError, type Backend } from "../commands/backend";
  import type { ForcePushPlan } from "../commands/types";

  const dialog: GitDialogProps = $props();
  const cfg = $derived(dialog.props as { backend: Backend; branch?: string });

  let plan = $state<ForcePushPlan | null>(null);
  let error = $state<string | null>(null);
  let message = $state<string | null>(null);
  let busy = $state(false);

  const short = (id: string) => id.slice(0, 7);
  const shown = $derived(plan ? `${plan.remote}/${plan.remote_ref.replace(/^refs\/heads\//, "")}` : "");

  $effect(() => {
    const request = cfg.branch ? { branch: cfg.branch, expect: "" } : { expect: "" };
    void cfg.backend.lease.plan(request).then(
      (p) => (plan = p),
      (e) => (error = BackendError.from(e).message),
    );
  });

  async function push() {
    if (!plan) return;
    busy = true;
    error = null;
    try {
      const done = await cfg.backend.lease.push(cfg.branch ? { branch: cfg.branch, expect: plan.expect } : { expect: plan.expect });
      message = done.message;
    } catch (e) {
      error = BackendError.from(e).message;
    } finally {
      busy = false;
    }
  }
</script>

<div class="lease" data-testid="lease-dialog">
  {#if message}
    <p class="done" data-testid="lease-done">{message}</p>
    <p class="hint">Undo (⌘/Ctrl+Z) puts the server back as long as nobody pushed on top.</p>
    <div class="buttons">
      <Button variant="primary" data-testid="lease-close" onclick={() => dialog.close(true)}>Close</Button>
    </div>
  {:else if plan}
    {#each plan.plan.steps as step (step)}<p>{step}</p>{/each}
    {#if plan.overwritten.length > 0}
      <p class="label">Commits that go away on {shown}</p>
      <ul class="commits" data-testid="lease-overwritten">
        {#each plan.overwritten as c (c.oid)}
          <li><code>{short(c.oid)}</code> {c.summary} <span class="author">{c.author}</span></li>
        {/each}
      </ul>
    {/if}
    <dl class="facts">
      <dt>Expected on the server</dt>
      <dd data-testid="lease-expect">
        {#if plan.expect}<code>{short(plan.expect)}</code> (the push is refused if {shown} is anything else){:else}nothing yet (a new branch){/if}
      </dd>
      <dt>Sent</dt>
      <dd><code>{plan.local ? short(plan.local) : "–"}</code> ({plan.branch})</dd>
      {#if plan.plan.backup}
        <dt>Backup</dt>
        <dd data-testid="lease-backup">
          <code>refs/repotailor/backup/…/remote-{plan.remote}-{plan.remote_ref.replace(/^refs\/heads\//, "")}</code> keeps what is there now
        </dd>
      {/if}
    </dl>
    {#each plan.plan.warnings ?? [] as w (w)}<p class="warning">{w}</p>{/each}
    {#if plan.plan.blocked}<p class="blocked" role="alert" data-testid="lease-blocked">{plan.plan.blocked.message}</p>{/if}
    {#if error}<p class="error" role="alert" data-testid="lease-error">{error}</p>{/if}
    <div class="buttons">
      <Button onclick={() => dialog.close(false)}>Cancel</Button>
      <Button variant="danger" data-testid="lease-push" disabled={!!plan.plan.blocked || busy} loading={busy} onclick={push}>
        Force push with lease
      </Button>
    </div>
  {:else if error}
    <p class="error" role="alert" data-testid="lease-error">{error}</p>
    <div class="buttons"><Button onclick={() => dialog.close(false)}>Close</Button></div>
  {:else}
    <p class="hint">Planning…</p>
  {/if}
</div>

<style>
  .lease {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
  }
  p {
    margin: 0;
  }
  .label {
    font-weight: 600;
  }
  .commits {
    margin: 0;
    padding-left: var(--rt-space-4);
    max-height: 200px;
    overflow: auto;
  }
  .author,
  .hint {
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
  }
  .facts {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--rt-space-1) var(--rt-space-3);
    margin: 0;
  }
  dt {
    color: var(--rt-fg-muted);
  }
  dd {
    margin: 0;
  }
  .warning {
    color: var(--rt-warn, #b7791f);
  }
  .blocked,
  .error {
    color: var(--rt-danger, #c0392b);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--rt-space-3);
  }
</style>

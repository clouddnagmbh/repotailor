<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 2, strand F: the secret rescue wizard. Lists what the scanner found (the value is masked,
     it never reaches this window), previews what the rescue would rewrite, and runs it. Only
     unpublished history is rewritten; for a secret a server already has, the advice is to
     revoke it. The old commits stay under a backup ref, and the operation can be undone. -->
<script lang="ts">
  import type { GitDialogProps } from "@tailor-kit/git-ui";
  import { Button, Checkbox, TextField } from "@tailor-kit/ui";

  import type { Backend } from "../commands/backend";
  import type { CommitFinding, DryRun } from "../commands/types";

  const dialog: GitDialogProps = $props();
  const cfg = $derived(dialog.props as { backend: Backend; findings: CommitFinding[] });

  const key = (f: CommitFinding) => `${f.commit}:${f.path}:${f.line}`;
  let chosen = $state<Record<string, boolean>>({});
  let replacement = $state("{{removed}}");
  let plan = $state<DryRun | null>(null);
  let message = $state<string | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);

  const selected = $derived(cfg.findings.filter((f) => chosen[key(f)] !== false));

  function changed() {
    plan = null;
    error = null;
  }

  async function preview() {
    busy = true;
    error = null;
    try {
      plan = await cfg.backend.secrets.rescuePlan({ findings: selected, replacement });
    } catch (e) {
      plan = null;
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }

  async function run() {
    busy = true;
    error = null;
    try {
      const done = await cfg.backend.secrets.rescue({ findings: selected, replacement });
      message = done.message;
      plan = null;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="rescue" data-testid="rescue-dialog">
  {#if message}
    <p data-testid="rescue-done" class="done">{message}</p>
    <div class="buttons">
      <Button variant="primary" data-testid="rescue-close" onclick={() => dialog.close(true)}>Close</Button>
    </div>
  {:else}
    <p>
      These places hold a password, key or token. RepoTailor replaces it in the commits you have not published yet; the
      commits keep their messages and authors. It never shows the value.
    </p>
    <ul class="findings" data-testid="rescue-findings">
      {#each cfg.findings as f (key(f))}
        <li>
          <Checkbox
            label={`${f.path}:${f.line} ${f.kind}`}
            checked={chosen[key(f)] !== false}
            onchange={(e: Event) => {
              chosen[key(f)] = (e.currentTarget as HTMLInputElement).checked;
              changed();
            }}
          />
          <code>{f.snippet}</code>
          <span class="commit">in {f.commit.slice(0, 7)}</span>
        </li>
      {/each}
    </ul>
    <TextField label="Replace it with" data-testid="rescue-replacement" bind:value={replacement} oninput={changed} />
    {#if plan}
      <section data-testid="rescue-plan" aria-label="Preview">
        <p>{plan.summary}</p>
        {#if !plan.blocked}
          <p data-testid="rescue-plan-counts">
            {plan.left_behind?.length ?? 0} commit(s) are rewritten on {plan.refs.map((r) => r.name.replace("refs/heads/", "")).join(", ")};
            {plan.files.length} file(s) change.
          </p>
        {/if}
        {#each plan.warnings ?? [] as w (w)}<p class="warning">{w}</p>{/each}
        {#if plan.blocked}<p class="blocked" role="alert" data-testid="rescue-blocked">{plan.blocked.message}</p>{/if}
      </section>
    {/if}
    {#if error}<p class="error" role="alert" data-testid="rescue-error">{error}</p>{/if}
    <div class="buttons">
      <Button variant="ghost" onclick={() => dialog.close(false)}>Cancel</Button>
      <Button data-testid="rescue-preview" disabled={busy || selected.length === 0 || !replacement.trim()} onclick={preview}>
        Preview
      </Button>
      <Button variant="primary" data-testid="rescue-run" disabled={busy || !plan || !!plan.blocked} onclick={run}>
        Remove from history
      </Button>
    </div>
  {/if}
</div>

<style>
  .rescue {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
    padding: var(--rt-space-4);
  }
  p {
    margin: 0;
  }
  .findings {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-2);
  }
  code {
    display: block;
    font: var(--rt-font-mono, 12px monospace);
    color: var(--rt-fg-muted);
  }
  .commit,
  .warning {
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
  }
  .blocked,
  .error {
    color: var(--rt-danger, #b00020);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--rt-space-2);
  }
</style>

<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 7, strand E: "Regenerate lockfile…". A conflicted lockfile is not merged line by line:
     the tool that writes it produces it again from the manifest the merge already settled. This
     dialog shows exactly which command runs, where, and from which file it starts (our side of the
     lockfile), runs it only after the button was pressed, and shows what it printed. When it fails
     the file is as it was. The result is one operation; undo (⌘/Ctrl+Z) brings the conflict back. -->
<script lang="ts">
  import { tick } from "svelte";
  import type { GitDialogProps } from "@tailor-kit/git-ui";
  import { Button } from "@tailor-kit/ui";

  import { BackendError, type Backend } from "../commands/backend";
  import type { RegeneratePlan } from "../commands/types";
  import { commandLine } from "./model";

  const dialog: GitDialogProps = $props();
  const cfg = $derived(dialog.props as { backend: Backend; path: string });

  let plan = $state<RegeneratePlan | null>(null);
  let planError = $state<string | null>(null);
  let output = $state<string | null>(null);
  let failed = $state(false);
  let done = $state(false);
  let busy = $state(false);
  /** What the command printed so far, while it runs. */
  let live = $state("");
  let box = $state<HTMLPreElement | null>(null);
  /** False once the user scrolled up from the end: the live output then stays where it is. */
  let follow = true;

  function onScroll() {
    if (box) follow = box.scrollHeight - box.scrollTop - box.clientHeight < 24;
  }

  $effect(() => {
    // Subscribed for the whole life of the dialog; only a running command prints.
    return cfg.backend.lockfile.onOutput((o) => {
      if (!busy || o.path !== plan?.path) return;
      live += o.data;
      if (follow) void tick().then(() => box && (box.scrollTop = box.scrollHeight));
    });
  });

  $effect(() => {
    void cfg.backend.lockfile.plan(cfg.path).then(
      (p) => (plan = p),
      (e) => (planError = BackendError.from(e).message),
    );
  });

  async function run() {
    if (!plan) return;
    busy = true;
    live = "";
    follow = true;
    output = null;
    failed = false;
    try {
      const r = await cfg.backend.lockfile.regenerate(plan);
      output = r.message;
      done = true;
    } catch (e) {
      output = BackendError.from(e).message;
      failed = true;
    } finally {
      busy = false;
    }
  }
</script>

<div class="lockfile" data-testid="lockfile-dialog">
  {#if planError}
    <p class="error" role="alert" data-testid="lockfile-error">{planError}</p>
    <div class="buttons"><Button onclick={() => dialog.close(false)}>Close</Button></div>
  {:else if !plan}
    <p class="hint">Planning…</p>
  {:else}
    {#if !done}
      <p>
        <code>{plan.path.slice(1)}</code> is produced again from the manifest the merge settled, instead of being merged line by line. It starts from
        your version of the file, so the versions already locked stay as they are.
      </p>
      <dl class="facts">
        <dt>Runs</dt>
        <dd><code data-testid="lockfile-command">{commandLine(plan.command)}</code></dd>
        <dt>In</dt>
        <dd><code data-testid="lockfile-cwd">{plan.cwd}</code></dd>
        {#if plan.overridden}
          <dt>From</dt>
          <dd data-testid="lockfile-overridden">.repotailor.yml (not RepoTailor's own command)</dd>
        {/if}
      </dl>
      <p class="hint">Nothing runs until you press the button. The command may download package information, as it does in a terminal. If it fails, the file stays as it is.</p>
    {/if}
    {#if busy}
      <p class="label" data-testid="lockfile-running">Running <code>{commandLine(plan.command)}</code>…</p>
      <pre class="output" bind:this={box} onscroll={onScroll} data-testid="lockfile-live" role="log" aria-live="off">{live}</pre>
    {:else if output !== null}
      <p class="label">{failed ? "It did not work" : "Done"}</p>
      <pre class="output" class:bad={failed} data-testid="lockfile-output" role={failed ? "alert" : "status"}>{output}</pre>
    {/if}
    {#if done}
      <p class="hint">The file is staged as the resolution. Undo (⌘/Ctrl+Z) brings the conflict back.</p>
      <div class="buttons"><Button variant="primary" data-testid="lockfile-close" onclick={() => dialog.close(true)}>Close</Button></div>
    {:else}
      <div class="buttons">
        <Button onclick={() => dialog.close(false)}>Cancel</Button>
        <Button variant="primary" data-testid="lockfile-run" disabled={busy} loading={busy} onclick={run}>
          {failed ? "Run again" : "Regenerate lockfile"}
        </Button>
      </div>
    {/if}
  {/if}
</div>

<style>
  .lockfile {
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
  .output {
    margin: 0;
    max-height: 260px;
    overflow: auto;
    padding: var(--rt-space-3);
    background: var(--rt-bg-subtle, rgba(127, 127, 127, 0.1));
    border-radius: var(--rt-radius-sm, 4px);
    font: var(--rt-font-mono, 12px monospace);
    white-space: pre-wrap;
    word-break: break-word;
  }
  .output.bad,
  .error {
    color: var(--rt-danger, #c0392b);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--rt-space-2);
  }
</style>

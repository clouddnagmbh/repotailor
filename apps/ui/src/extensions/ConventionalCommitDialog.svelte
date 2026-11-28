<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Strand F: Conventional Commit help. Reads the message of the commit form, lets the user pick
     type, scope and breaking change, and writes the message back. Nothing is committed here. -->
<script lang="ts">
  import type { GitDialogProps } from "@tailor-kit/git-ui";
  import { Button, Checkbox, Select, TextField } from "@tailor-kit/ui";
  import { untrack } from "svelte";

  import { CONVENTIONAL_TYPES, conventionalProblem, formatConventional, parseConventional } from "./sync-text";

  const dialog: GitDialogProps = $props();
  const cfg = $derived(dialog.props as { message: string; apply: (text: string) => void });

  // The dialog edits a copy of the message it was opened with.
  const start = untrack(() => parseConventional(cfg.message));
  let type = $state(start.type);
  let scope = $state(start.scope);
  let breaking = $state(start.breaking);
  let breakingNote = $state(start.breakingNote);
  let description = $state(start.description);
  const body = start.body;

  const value = $derived({ type, scope, breaking, breakingNote, description, body });
  const problem = $derived(conventionalProblem(value));
  const preview = $derived(formatConventional(value));

  function use(event?: SubmitEvent) {
    event?.preventDefault();
    if (problem) return;
    cfg.apply(preview);
    dialog.close(preview);
  }
</script>

<form class="conventional" data-testid="conventional-commit" onsubmit={use}>
  <Select label="Type" data-testid="cc-type" bind:value={type} options={CONVENTIONAL_TYPES.map((t) => ({ value: t.type, label: t.label }))} />
  <TextField label="Scope (optional)" data-testid="cc-scope" placeholder="api" bind:value={scope} />
  <TextField label="Description" data-testid="cc-description" placeholder="what changes, in a few words" bind:value={description} />
  <Checkbox label="Breaking change" data-testid="cc-breaking" bind:checked={breaking} />
  {#if breaking}
    <TextField label="What breaks (optional)" data-testid="cc-breaking-note" bind:value={breakingNote} />
  {/if}
  <pre class="preview" data-testid="cc-preview">{preview}</pre>
  {#if problem}<p class="problem" role="status">{problem}</p>{/if}
  <div class="buttons">
    <Button variant="ghost" type="button" onclick={() => dialog.close()}>Cancel</Button>
    <Button variant="primary" type="submit" data-testid="cc-use" disabled={problem !== null}>Use message</Button>
  </div>
</form>

<style>
  .conventional {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
    padding: var(--rt-space-4);
  }
  .preview {
    margin: 0;
    padding: var(--rt-space-2) var(--rt-space-3);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-sm, 4px);
    font: var(--rt-font-mono, 12px monospace);
    white-space: pre-wrap;
  }
  .problem {
    margin: 0;
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--rt-space-2);
  }
</style>

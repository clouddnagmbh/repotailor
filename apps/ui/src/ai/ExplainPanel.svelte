<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The answer of "Explain" (wave 8, strand F): streams while the call runs, can be stopped and
     copied. The inspector tab "Explain" and, in a window without an inspector, a dialog show it. -->
<script lang="ts">
  import { Markdown } from "@tailor-kit/ai-ui";
  import { Button } from "@tailor-kit/ui";

  import type { AiInline } from "./controller.svelte";

  let { ai }: { ai: AiInline } = $props();
  const e = $derived(ai.explain);
  let copied = $state(false);

  async function copy() {
    try {
      await navigator.clipboard.writeText(e.text);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch {
      // The clipboard can be blocked; the text is selectable.
    }
  }
</script>

<div class="explain" data-testid="ai-explain" data-state={e.status}>
  {#if e.status === "idle"}
    <p class="empty">Select a commit, a file or your changes and press <kbd>⌘⇧E</kbd> (Ctrl+Shift+E) to have it explained. You see what is sent first.</p>
  {:else}
    <h3 data-testid="ai-explain-title">{e.title}</h3>
    {#if e.text}
      <div class="answer" data-testid="ai-explain-text" aria-live="polite"><Markdown text={e.text} /></div>
    {:else if e.status === "running"}
      <p class="muted" role="status">Waiting for the provider…</p>
    {/if}
    {#if e.message}
      <p class:error={e.status === "error"} class="muted" role={e.status === "error" ? "alert" : "status"} data-testid="ai-explain-message">{e.message}</p>
    {/if}
    <div class="buttons">
      {#if e.status === "running"}
        <Button size="sm" data-testid="ai-explain-stop" onclick={() => ai.stop()}>Stop</Button>
      {:else if e.text}
        <Button size="sm" variant="ghost" data-testid="ai-explain-copy" onclick={copy}>{copied ? "Copied" : "Copy"}</Button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .explain {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
    padding: var(--rt-space-4);
    min-width: 0;
  }
  h3 {
    margin: 0;
    font: var(--rt-font-small);
    font-weight: 600;
  }
  p {
    margin: 0;
  }
  .empty,
  .muted {
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
  }
  .error {
    color: var(--rt-danger, #b3261e);
  }
  .answer {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--rt-space-3);
  }
  kbd {
    font: inherit;
    padding: 0 4px;
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-sm);
  }
</style>

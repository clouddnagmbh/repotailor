<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The floating parts of AI at the place of the task (wave 8, strand F), mounted once per window
     next to the document body so no shell file has to host them: the consent popover of every call,
     the short notice when AI is off or failed, and the kit's settings dialog for "Set up with your
     own key". -->
<script lang="ts">
  import { ConsentPopover, SettingsDialog, setAiHost } from "@tailor-kit/ai-ui";
  import { Button } from "@tailor-kit/ui";

  import type { AiInline } from "./controller.svelte";
  import { AiHostState } from "./host.svelte";

  let { ai }: { ai: AiInline } = $props();

  // svelte-ignore state_referenced_locally
  const host = new AiHostState(ai.app.backend, () => ai.closeSetup());
  setAiHost(host);
  $effect(() => {
    if (ai.setupOpen) void host.reload();
  });

  const notice = $derived(ai.notice);
  const style = $derived.by(() => {
    const a = notice?.anchor;
    if (!a || typeof window === "undefined") return "top: 48px; left: 50%; transform: translateX(-50%);";
    const r = a instanceof HTMLElement ? a.getBoundingClientRect() : a;
    const left = Math.max(8, Math.min(window.innerWidth - 388, r.left));
    return `top: ${Math.min(window.innerHeight - 140, r.bottom + 6)}px; left: ${left}px;`;
  });

  function onkey(e: KeyboardEvent) {
    if (e.key === "Escape" && ai.notice) {
      e.stopPropagation();
      ai.dismissNotice();
    }
  }
</script>

{#if ai.consent}
  {@const c = ai.consent}
  {#key c}
    <ConsentPopover
      preview={c.preview}
      title={c.title}
      anchor={c.anchor}
      onsend={() => c.settle("send")}
      oncancel={() => c.settle("cancel")}
      onshow={() => c.settle("show")}
    />
  {/key}
{/if}

{#if notice}
  <div class="notice" role="alertdialog" aria-label="AI" tabindex="-1" {style} data-testid="ai-notice" data-kind={notice.kind} onkeydown={onkey}>
    <p>{notice.text}</p>
    <div class="buttons">
      <Button size="sm" variant="ghost" data-testid="ai-notice-close" onclick={() => ai.dismissNotice()}>Close</Button>
      {#if notice.kind === "setup"}
        <Button size="sm" variant="primary" data-testid="ai-notice-setup" onclick={() => ai.setup()}>Set up with your own key…</Button>
      {:else if notice.kind === "device-off"}
        <Button size="sm" variant="primary" data-testid="ai-notice-turn-on" onclick={() => ai.turnOnForDevice()}>Turn on here</Button>
      {/if}
    </div>
  </div>
{/if}

{#if ai.setupOpen}<SettingsDialog />{/if}

<style>
  .notice {
    position: fixed;
    z-index: 60;
    box-sizing: border-box;
    width: 380px;
    max-width: calc(100vw - 16px);
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
    padding: var(--rt-space-4);
    color: var(--rt-fg);
    background: var(--rt-surface-1, var(--rt-surface-2));
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md);
    box-shadow: var(--rt-shadow-3, 0 8px 24px rgb(0 0 0 / 0.25));
  }
  p {
    margin: 0;
    font: var(--rt-font-small);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--rt-space-3);
  }
</style>

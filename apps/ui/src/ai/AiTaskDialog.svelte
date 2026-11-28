<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- One AI task in a dialog (wave 4, strand E): check that AI is set up and allowed here, show exactly
     what will be sent (masked) when the settings ask for it, stream the answer, let the user stop it.
     Nothing is applied: a commit message goes into the commit form only when the user presses "Use
     message", an explanation is just text. The key never reaches this code. -->
<script lang="ts">
  import { Markdown, PreviewDialog, SettingsDialog, nextCallId, setAiHost } from "@tailor-kit/ai-ui";
  import type { GitDialogProps } from "@tailor-kit/git-ui";
  import { Button } from "@tailor-kit/ui";
  import { onDestroy, onMount } from "svelte";

  import { BackendError, type Backend } from "../commands/backend";
  import type { AiPolicy, AiPreview, AiSettings, AiTask, AiTaskResult } from "../commands/types";
  import { AiHostState } from "./host.svelte";

  const dialog: GitDialogProps = $props();
  const cfg = $derived(
    dialog.props as { backend: Backend; task: AiTask; apply?: (text: string) => void; reload?: () => void },
  );

  type Step =
    | { kind: "checking" }
    | { kind: "setup" }
    | { kind: "off"; policy: AiPolicy }
    | { kind: "preview"; preview: AiPreview }
    | { kind: "running" }
    | { kind: "done"; result: AiTaskResult }
    | { kind: "error"; message: string; cancelled: boolean };

  let step = $state<Step>({ kind: "checking" });
  let streamed = $state("");
  let configuring = $state(false);
  let callId: string | null = null;

  // svelte-ignore state_referenced_locally
  const host = new AiHostState(cfg.backend, () => {
    configuring = false;
    void start();
  });
  setAiHost(host);

  const ai = $derived(cfg.backend.ai);
  const isMessage = $derived(cfg.task.task === "commit-message");

  const messageOf = (e: unknown) => BackendError.from(e).message;

  async function start() {
    streamed = "";
    step = { kind: "checking" };
    try {
      const settings: AiSettings | null = await ai.settings();
      if (!settings || settings.profiles.length === 0) {
        step = { kind: "setup" };
        return;
      }
      const policy = await ai.policy();
      if (policy.file_off || policy.device_off) {
        step = { kind: "off", policy };
        return;
      }
      const preview = await ai.preview(cfg.task);
      if (preview.required) {
        step = { kind: "preview", preview };
        return;
      }
      await run();
    } catch (e) {
      step = { kind: "error", message: messageOf(e), cancelled: false };
    }
  }

  /** The user saw the preview and pressed Send (`remember`: "do not show this automatically"). */
  async function sent(preview: AiPreview, remember: boolean) {
    try {
      if (remember) {
        const s = await ai.settings();
        if (s) await ai.setSettings({ ...s, preview: "on-request" });
      }
      if (preview.required) await ai.confirmPreview(preview.profile);
      await run();
    } catch (e) {
      step = { kind: "error", message: messageOf(e), cancelled: false };
    }
  }

  async function run() {
    const id = nextCallId();
    callId = id;
    streamed = "";
    step = { kind: "running" };
    try {
      const result = await ai.run(id, cfg.task, (e) => {
        if (e.event.kind === "delta" && e.event.delta.kind === "text") streamed += e.event.delta.text;
      });
      step = { kind: "done", result };
    } catch (e) {
      const message = messageOf(e);
      step = { kind: "error", message: message === "cancelled" ? "Cancelled. Nothing was changed." : message, cancelled: message === "cancelled" };
    } finally {
      callId = null;
    }
  }

  function stop() {
    if (callId) void ai.cancel(callId);
  }

  async function turnOn() {
    try {
      await ai.setDeviceOptOut(false);
      await start();
    } catch (e) {
      step = { kind: "error", message: messageOf(e), cancelled: false };
    }
  }

  function use() {
    if (step.kind !== "done") return;
    cfg.apply?.(step.result.text);
    dialog.close(true);
  }

  onMount(() => void start());
  // Closing the dialog while the call runs stops it.
  onDestroy(stop);
</script>

<div class="task" data-testid="ai-task" data-state={step.kind}>
  {#if step.kind === "checking"}
    <p class="hint" role="status">Checking…</p>
  {:else if step.kind === "setup"}
    <p data-testid="ai-not-set-up">AI is off until you set up a provider with your own key (or a local model). RepoTailor has no AI of its own and no account.</p>
    <div class="buttons">
      <Button variant="ghost" onclick={() => dialog.close()}>Close</Button>
      <Button variant="primary" data-testid="ai-setup" onclick={() => (configuring = true)}>Set up AI…</Button>
    </div>
  {:else if step.kind === "off"}
    {#if step.policy.file_off}
      <p data-testid="ai-off">The team turned AI off for this repository in <code>.repotailor.yml</code>.</p>
      <div class="buttons"><Button variant="primary" onclick={() => dialog.close()}>Close</Button></div>
    {:else}
      <p data-testid="ai-off">AI is turned off for this repository on this device.</p>
      <div class="buttons">
        <Button variant="ghost" onclick={() => dialog.close()}>Close</Button>
        <Button variant="primary" data-testid="ai-turn-on" onclick={turnOn}>Turn on for this repository</Button>
      </div>
    {/if}
  {:else if step.kind === "preview"}
    <p class="hint">This is the first call to this provider. Check what is sent: secrets are already replaced by ***.</p>
    {#key step.preview}
      <PreviewDialog
        close={(r) => {
          const a = r as { send?: boolean; remember?: boolean } | undefined;
          if (a?.send === true && step.kind === "preview") void sent(step.preview, a.remember === true);
          else dialog.close();
        }}
        props={{ preview: step.preview }}
      />
    {/key}
  {:else if step.kind === "running"}
    {#if isMessage}
      <pre class="stream" data-testid="ai-stream" aria-live="polite">{streamed || "…"}</pre>
    {:else if streamed}
      <div data-testid="ai-stream" aria-live="polite"><Markdown text={streamed} /></div>
    {:else}
      <p class="hint" role="status">Waiting for the provider…</p>
    {/if}
    <div class="buttons"><Button variant="ghost" data-testid="ai-task-cancel" onclick={stop}>Cancel</Button></div>
  {:else if step.kind === "done"}
    {#if isMessage}
      <pre class="stream" data-testid="ai-result">{step.result.text}</pre>
      <p class="hint">Nothing is committed. “Use message” puts this into the commit form, where you can still change it.</p>
      <div class="buttons">
        <Button variant="ghost" onclick={() => dialog.close()}>Close</Button>
        <Button variant="ghost" data-testid="ai-retry" onclick={start}>Try again</Button>
        <Button variant="primary" data-testid="ai-use" onclick={use}>Use message</Button>
      </div>
    {:else}
      <div data-testid="ai-result"><Markdown text={step.result.text} /></div>
      <div class="buttons">
        <Button variant="ghost" data-testid="ai-retry" onclick={start}>Explain again</Button>
        <Button variant="primary" data-testid="ai-close" onclick={() => dialog.close()}>Close</Button>
      </div>
    {/if}
  {:else}
    <p class="error" role="alert" data-testid="ai-error">{step.message}</p>
    <div class="buttons">
      <Button variant="ghost" onclick={() => dialog.close()}>Close</Button>
      {#if !step.cancelled}<Button variant="ghost" data-testid="ai-settings-open" onclick={() => (configuring = true)}>AI settings…</Button>{/if}
      <Button variant="primary" data-testid="ai-retry" onclick={start}>Try again</Button>
    </div>
  {/if}
  {#if configuring}<SettingsDialog />{/if}
</div>

<style>
  .task {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
    padding: var(--rt-space-4);
    min-width: 0;
  }
  .stream {
    margin: 0;
    padding: var(--rt-space-3);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-sm);
    background: var(--rt-surface-2);
    font: var(--rt-font-mono, monospace);
    white-space: pre-wrap;
    max-height: 320px;
    overflow: auto;
  }
  .hint {
    margin: 0;
    color: var(--rt-fg-muted);
    font: var(--rt-font-caption);
  }
  .error {
    margin: 0;
    color: var(--rt-danger, #b3261e);
  }
  p {
    margin: 0;
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--rt-space-3);
  }
</style>

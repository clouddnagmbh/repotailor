<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The host-key question (wave 1, strand A, gate point A-4): while a fetch, clone or push waits
     for an answer about a new or changed server key, this asks with the fingerprint. A changed
     key offers no "always" (remove the old entry in the SSH settings first). Mounted once on its
     own (not through the shell's DialogHost), so it never replaces a dialog that started the
     connection, such as the clone dialog. -->
<script lang="ts">
  import { Banner, Button, Dialog, DialogFooter } from "@tailor-kit/ui";

  import type { SshApi } from "../commands/backend";
  import type { HostKeyDecision, HostKeyPrompt } from "../commands/types";

  let { ssh, every = 1000 }: { ssh: SshApi; /** Polling interval in ms. */ every?: number } = $props();

  let prompt = $state<HostKeyPrompt | null>(null);
  let error = $state("");

  async function poll(): Promise<void> {
    if (document.visibilityState !== "visible") return;
    try {
      const open = await ssh.pendingHostKeys();
      if (prompt === null || !open.some((p) => p.id === prompt?.id)) prompt = open[0] ?? null;
    } catch {
      // The next round tries again; a backend without SSH simply never asks.
    }
  }

  $effect(() => {
    void poll();
    const timer = setInterval(() => void poll(), every);
    return () => clearInterval(timer);
  });

  async function answer(decision: HostKeyDecision): Promise<void> {
    const open = prompt;
    if (!open) return;
    error = "";
    try {
      await ssh.answerHostKey(open.id, decision);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
    prompt = null;
    await poll();
  }
</script>

{#if prompt}
  <Dialog
    title={prompt.problem === "changed" ? "The server's key has changed" : "Trust this server?"}
    icon={prompt.problem === "changed" ? "warning" : "lock"}
    testid="ssh-host-key"
    closeOnBackdrop={false}
    onclose={() => answer("reject")}
  >
    {#if prompt.problem === "changed"}
      <Banner tone="danger">
        {prompt.host} shows a different key than the one in known_hosts. This can mean someone is
        intercepting the connection. Only continue if the server's owner told you the key changed.
      </Banner>
    {:else}
      <p>RepoTailor has not connected to <strong>{prompt.host}</strong> before. Compare the fingerprint with the one your Git host publishes.</p>
    {/if}
    <dl>
      <dt>Host</dt>
      <dd data-testid="ssh-host-key-host">{prompt.host}</dd>
      <dt>Key</dt>
      <dd>{prompt.key_type}</dd>
      <dt>Fingerprint</dt>
      <dd><code data-testid="ssh-host-key-fingerprint">{prompt.fingerprint}</code></dd>
      {#if prompt.previous_fingerprint}
        <dt>Known until now</dt>
        <dd><code>{prompt.previous_fingerprint}</code></dd>
      {/if}
    </dl>
    {#if error}<Banner tone="danger">{error}</Banner>{/if}
    <DialogFooter>
      <Button variant="ghost" data-testid="ssh-host-key-reject" onclick={() => answer("reject")}>Cancel</Button>
      <Button variant="secondary" data-testid="ssh-host-key-once" onclick={() => answer("trust-once")}>Trust once</Button>
      {#if prompt.problem === "unknown"}
        <Button variant="primary" data-testid="ssh-host-key-always" onclick={() => answer("trust-always")}>Always trust</Button>
      {/if}
    </DialogFooter>
  </Dialog>
{/if}

<style>
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--rt-space-2) var(--rt-space-5);
    margin: var(--rt-space-5) 0 0;
  }
  dt {
    color: var(--rt-fg-muted);
  }
  dd {
    margin: 0;
    word-break: break-all;
  }
  code {
    font-family: var(--rt-font-mono);
  }
</style>

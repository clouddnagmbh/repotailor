<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 3, strand A: a rebase in progress (`rebase/progress`): which step of how many, why it
     stopped (a conflict, an `edit`, a message it waits for), and what to do: Continue (with the
     message when it asks for one), Skip this commit, Abort. A rebase `git rebase` started shows
     here the same way: it is `.git/rebase-merge/`. Each button is one operation. -->
<script lang="ts">
  import { getGitHost, type ExtensionGitViewProps } from "@tailor-kit/git-ui";
  import { Banner, Button, EmptyState, Progress, TextArea } from "@tailor-kit/ui";

  import type { Backend } from "../commands/backend";
  import type { RebaseOutcome, RebaseProgress } from "../commands/types";
  import { KIND_LABEL } from "./model";
  import { boundRebase, headline, position, why } from "./state.svelte";

  let { repository, close }: ExtensionGitViewProps = $props();

  const host = getGitHost();
  const backend = host.backend as Backend;
  const store = boundRebase();
  const progress = $derived(store.get(repository));

  let text = $state("");
  let seen = "";
  let busy = $state<"continue" | "skip" | "abort" | null>(null);
  let error = $state<string | null>(null);

  // A new stop starts from the message the rebase proposes.
  $effect(() => {
    const p = progress;
    const key = p ? `${p.stopped_at}:${p.stop}` : "";
    if (key !== seen) {
      seen = key;
      text = p?.message ?? "";
    }
  });

  const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
  const wantsMessage = (p: RebaseProgress) => p.stop === "message";

  async function run(kind: "continue" | "skip" | "abort"): Promise<void> {
    const p = progress;
    if (!p) return;
    busy = kind;
    error = null;
    try {
      await store.baseline();
      let out: RebaseOutcome | null = null;
      if (kind === "abort") await backend.rebase.abort();
      else if (kind === "skip") out = await backend.rebase.skip();
      else out = await backend.rebase.continue(wantsMessage(p) && text.trim() ? text : undefined);
      await store.settle(out);
      if (!out?.stopped) close();
    } catch (e) {
      error = message(e);
    } finally {
      busy = null;
    }
  }

  const short = (id: string) => id.slice(0, 7);
</script>

<div class="progress" data-testid="rebase-progress">
  {#if !progress}
    <EmptyState icon="commit" title="No rebase in progress" text="Start one from a branch or a commit: “Interactive rebase…”.">
      {#snippet actions()}<Button variant="ghost" onclick={close}>Close</Button>{/snippet}
    </EmptyState>
  {:else}
    {@const at = position(progress)}
    <header class="head">
      <h2 data-testid="rebase-progress-title">{headline(progress)}</h2>
      <p class="step" data-testid="rebase-progress-step">Step {at.at} of {at.of}</p>
      <Progress value={at.at - 1} max={at.of} label="Rebase progress" />
    </header>

    <Banner tone={progress.stop === "conflict" ? "warn" : "info"} title={progress.stopped_at ? `Stopped at ${short(progress.stopped_at)}` : "Stopped"} data-testid="rebase-progress-why">
      {why(progress)}
    </Banner>
    {#if progress.conflicts?.length}
      <ul class="conflicts" data-testid="rebase-progress-conflicts">
        {#each progress.conflicts as f (f)}<li><code>{f}</code></li>{/each}
      </ul>
    {/if}
    {#if error}
      <Banner tone="danger" data-testid="rebase-progress-error">{error}</Banner>
    {/if}

    {#if wantsMessage(progress)}
      <TextArea rows={4} label="Message" bind:value={text} data-testid="rebase-progress-message" />
    {/if}

    <div class="buttons">
      <Button variant="primary" icon="play" loading={busy === "continue"} disabled={busy !== null} onclick={() => run("continue")} data-testid="rebase-continue">Continue</Button>
      <Button loading={busy === "skip"} disabled={busy !== null} onclick={() => run("skip")} data-testid="rebase-skip">Skip this commit</Button>
      <Button variant="danger" loading={busy === "abort"} disabled={busy !== null} onclick={() => run("abort")} data-testid="rebase-abort">Abort rebase</Button>
    </div>

    <div class="lists">
      <section aria-label="Done">
        <h3>Done ({progress.done.length})</h3>
        <ul data-testid="rebase-progress-done">
          {#each progress.done as s (s.commit)}<li><span>{KIND_LABEL[s.kind]}</span> <code>{short(s.commit)}</code></li>{/each}
        </ul>
      </section>
      <section aria-label="Still to do">
        <h3>Still to do ({progress.todo.length})</h3>
        <ul data-testid="rebase-progress-todo">
          {#each progress.todo as s (s.commit)}<li><span>{KIND_LABEL[s.kind]}</span> <code>{short(s.commit)}</code></li>{/each}
        </ul>
      </section>
    </div>
  {/if}
</div>

<style>
  .progress {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3, 12px);
    padding: var(--rt-space-3, 12px);
    max-width: 720px;
  }
  h2,
  h3 {
    margin: 0;
    font-size: var(--rt-font-size-lg, 15px);
  }
  h3 {
    font-size: var(--rt-font-size-md, 13px);
    color: var(--rt-text-muted);
  }
  .step {
    margin: 4px 0 8px;
    color: var(--rt-text-muted);
  }
  .conflicts,
  .lists ul {
    margin: 0;
    padding: 0 0 0 18px;
  }
  .buttons {
    display: flex;
    gap: var(--rt-space-2, 8px);
  }
  .lists {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--rt-space-3, 12px);
  }
  span {
    color: var(--rt-text-muted);
  }
  code {
    font-family: var(--rt-font-mono, monospace);
  }
</style>

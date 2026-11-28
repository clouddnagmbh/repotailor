<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- "Squash n commits" (wave 8): the selected commits of the graph become one. The dialog shows Before
     and After from the dry run, the message of the result, and one button. It is a rebase of the
     current branch (one operation, an undo, a backup); the commits above the selection are
     replayed on top. -->
<script lang="ts">
  import type { GitDialogProps } from "@tailor-kit/git-ui";
  import { Banner, Button, Skeleton, TextArea } from "@tailor-kit/ui";
  import { onMount } from "svelte";

  import type { Backend } from "../commands/backend";
  import type { DryRun, RebaseOutcome, RebaseRequest } from "../commands/types";
  import { squashRequest } from "./squash";
  import BeforeAfter from "./BeforeAfter.svelte";

  const dialog: GitDialogProps = $props();
  const cfg = $derived(dialog.props as { backend: Backend; commits: string[]; baseline: () => Promise<void>; done: (out: RebaseOutcome) => void });

  let before = $state<{ oid: string; subject: string }[]>([]);
  let count = $state(0);
  let message = $state("");
  let dry = $state<DryRun | null>(null);
  let request = $state<RebaseRequest | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);

  async function load(): Promise<void> {
    const b = cfg.backend;
    try {
      const info = await Promise.all(cfg.commits.map((c) => b.git.commitInfo(c)));
      // Oldest first, by the graph (the oids come newest first).
      const subjects = info.map((i) => i.message.split("\n")[0] ?? "").reverse();
      message = subjects.join("\n\n");
      const oldest = info[info.length - 1]!;
      const parent = oldest.parents[0];
      if (!parent) throw new Error("The oldest selected commit is the first one of the repository: there is nothing before it to squash into.");
      const todo = await b.rebase.todo({ onto: parent, upstream: parent });
      const picked = new Set(cfg.commits);
      before = todo.items.map((i) => ({ oid: i.step.commit, subject: i.subject }));
      count = todo.items.length - (cfg.commits.length - 1);
      await refresh(parent, todo.items.map((i) => i.step.commit), picked);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }

  async function refresh(parent: string, order: string[], picked: Set<string>): Promise<void> {
    request = squashRequest(parent, order, picked, message);
    dry = null;
    try {
      dry = await cfg.backend.rebase.preview(request);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }

  onMount(() => void load());

  async function start(): Promise<void> {
    if (!request || !dry || dry.blocked) return;
    busy = true;
    error = null;
    try {
      await cfg.baseline();
      const out = await cfg.backend.rebase.start({ ...request, steps: request.steps?.map((s) => (s.kind === "squash" ? { ...s, message } : s)) });
      // `cfg` reads the dialog's props, which are gone once it closes.
      const done = cfg.done;
      dialog.close(!out.stopped);
      done(out);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }

  function onkeydown(e: KeyboardEvent): void {
    if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      void start();
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="squash" data-testid="squash-dialog" {onkeydown}>
  {#if error}<Banner tone="danger" data-testid="squash-error">{error}</Banner>{/if}
  {#if !dry && !error}
    <Skeleton lines={4} label="Working out the result" />
  {/if}
  {#if dry}
    <BeforeAfter {before} {dry} {count} />
    {#if dry.conflicts?.length}
      <Banner tone="warn" title="It would stop with a conflict">{dry.conflicts.join(", ")}</Banner>
    {/if}
    {#if dry.blocked}<Banner tone="danger" data-testid="squash-blocked">{dry.blocked.message}</Banner>{/if}
    <label class="msg"
      >Message of the new commit
      <TextArea data-testid="squash-message" rows={4} bind:value={message} />
    </label>
    <p class="note">One operation: Undo (⌘/Ctrl+Z) brings the commits back.</p>
  {/if}
  <footer>
    <Button variant="ghost" onclick={() => dialog.close(false)}>Cancel</Button>
    <Button variant="primary" data-testid="squash-confirm" loading={busy} disabled={!dry || !!dry.blocked || message.trim() === ""} onclick={start}>Squash {cfg.commits.length} commits</Button>
  </footer>
</div>

<style>
  .squash {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-4);
  }
  .msg {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-2);
    font: var(--rt-font-small);
  }
  .note {
    margin: 0;
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: var(--rt-space-3);
  }
</style>

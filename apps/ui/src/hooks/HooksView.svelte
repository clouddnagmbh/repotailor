<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The view "Hooks" (wave 3, strand F): the output of the hook that is running right now, live and
     in the order it was printed, with a button to stop it, and the output of the last runs. The
     interface stays usable while a hook runs: this view only watches. -->
<script lang="ts">
  import type { ExtensionGitViewProps } from "@tailor-kit/git-ui";
  import { Badge, Banner, Button, EmptyState } from "@tailor-kit/ui";

  import { type HooksStore, hookWords, isRunning, outcome } from "./hooks-state.svelte";

  let { repository, props }: ExtensionGitViewProps = $props();

  const store = $derived(props.store as HooksStore | undefined);
  const runs = $derived(store?.get(repository) ?? []);
  const environment = $derived(store?.environment(repository) ?? null);
  let open = $state<Record<string, boolean>>({});

  const tone = (r: { exit_code?: number; cancelled: boolean }) =>
    r.cancelled ? "warn" : r.exit_code === undefined ? "neutral" : r.exit_code === 0 ? "ok" : "danger";
</script>

{#if !store}
  <EmptyState icon="code" title="Hooks" text="Open this view from the Git panel." />
{:else}
  <div class="pad">
    <p class="muted">
      Hooks run from <code>{environment?.hooks_path ?? "the hooks folder"}</code>, as Git runs them.
      {#if store.skipping}<strong data-testid="hooks-skipping">The next action skips pre-commit, commit-msg and pre-push.</strong>{/if}
    </p>
    {#if environment?.problem}
      <Banner tone="warn" title="Some hooks cannot run">{environment.problem}</Banner>
    {/if}
    {#if store.error}
      <Banner tone="warn">{store.error}</Banner>
    {/if}
  </div>
  {#if runs.length === 0}
    <EmptyState icon="code" title="No hook has run yet" text="Hooks run when you commit, merge, switch or push. Their output shows up here as it is printed." />
  {:else}
    <ul class="runs" data-testid="hook-runs">
      {#each runs as r (r.id)}
        {@const running = isRunning(r)}
        {@const lines = store.lines(r)}
        <li class="run" data-testid="hook-run" data-hook={r.name} data-state={running ? "running" : r.cancelled ? "cancelled" : r.exit_code === 0 ? "passed" : "failed"}>
          <header>
            <strong>{r.name}</strong>
            <Badge value={outcome(r)} tone={tone(r)} />
            <span class="muted">for {r.action}{running ? "" : `, ${(r.duration_ms / 1000).toFixed(1)} s`}</span>
            <span class="spacer"></span>
            {#if running}
              <Button size="sm" variant="danger" icon="close" onclick={() => store.cancel(r)} data-testid="hook-cancel">Stop {hookWords(r)}</Button>
            {:else if lines.length > 0}
              <Button size="sm" variant="ghost" onclick={() => (open[r.id] = !open[r.id])} data-testid="hook-toggle">{open[r.id] ? "Hide output" : "Show output"}</Button>
            {/if}
          </header>
          {#if running || open[r.id]}
            <pre class="output" data-testid="hook-output">{lines.join("\n")}</pre>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
{/if}

<style>
  .pad {
    padding: var(--rt-space-3, 12px) var(--rt-space-4, 16px);
    display: grid;
    gap: var(--rt-space-2, 8px);
  }
  .muted {
    color: var(--rt-text-muted, #666);
  }
  .runs {
    list-style: none;
    margin: 0;
    padding: 0 var(--rt-space-4, 16px) var(--rt-space-4, 16px);
    display: grid;
    gap: var(--rt-space-3, 12px);
  }
  .run header {
    display: flex;
    align-items: center;
    gap: var(--rt-space-2, 8px);
  }
  .spacer {
    flex: 1;
  }
  .output {
    margin: var(--rt-space-2, 8px) 0 0;
    padding: var(--rt-space-2, 8px) var(--rt-space-3, 12px);
    max-height: 18rem;
    overflow: auto;
    font-family: var(--rt-font-mono, monospace);
    font-size: 0.85em;
    white-space: pre-wrap;
    background: var(--rt-surface-sunken, #f4f4f4);
    border-radius: var(--rt-radius-2, 6px);
  }
</style>

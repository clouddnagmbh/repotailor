<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Settings "Hooks and tools" (wave 3, strand F): where the hooks of the active repository come
     from, which exist and can run, why some cannot (no shell on Windows), and the external diff
     and merge tools Git is set up with. Nothing is stored here: it all lives in the Git
     configuration (`core.hooksPath`, `diff.tool`, `merge.tool`, `difftool.<name>.cmd`,
     `mergetool.<name>.cmd`). -->
<script lang="ts">
  import { Badge, Banner, EmptyState } from "@tailor-kit/ui";

  import type { Backend } from "../commands/backend";
  import type { ExternalTool, HookEnvironment, HookInfo } from "../commands/types";

  let { backend }: { backend: Backend } = $props();

  let environment = $state<HookEnvironment | null>(null);
  let hooks = $state<HookInfo[]>([]);
  let tools = $state<ExternalTool[]>([]);
  let error = $state<string | undefined>();
  let loaded = $state(false);

  $effect(() => {
    void (async () => {
      try {
        [environment, hooks, tools] = await Promise.all([backend.hooks.environment(), backend.hooks.list(), backend.hooks.tools()]);
        error = undefined;
      } catch (e) {
        error = e instanceof Error ? e.message : String(e);
      } finally {
        loaded = true;
      }
    })();
  });
</script>

<section data-testid="settings-hooks">
  <h2>Hooks and tools</h2>
  {#if error}
    <Banner tone="warn" title="Could not read the hooks">{error}</Banner>
  {:else if !loaded}
    <p>Loading…</p>
  {:else}
    {#if environment}
      <p>
        Hooks of this repository come from <code data-testid="hooks-path">{environment.hooks_path}</code>
        (<code>core.hooksPath</code> in your Git configuration, else <code>.git/hooks</code>).
        {#if environment.shell}They run with <code>{environment.shell}</code>.{/if}
      </p>
      {#if environment.problem}
        <Banner tone="warn" title="Some hooks cannot run" data-testid="hooks-problem">{environment.problem}</Banner>
      {/if}
    {/if}
    {#if hooks.length === 0}
      <EmptyState icon="code" title="No hooks here" text="Put executable scripts named pre-commit, commit-msg, pre-push … in the hooks folder." />
    {:else}
      <ul data-testid="hooks-list">
        {#each hooks as h (h.name)}
          <li data-hook={h.name}>
            <strong>{h.name}</strong>
            <Badge value={h.runnable ? "runs" : "cannot run"} tone={h.runnable ? "ok" : "warn"} />
          </li>
        {/each}
      </ul>
    {/if}
    <h3>External tools</h3>
    <p>
      Set <code>diff.tool</code> and <code>merge.tool</code> in your Git configuration, as for <code>git difftool</code> and
      <code>git mergetool</code>. Tools listed here are the ones Git is configured with and the well-known ones found on this computer.
    </p>
    {#if tools.length === 0}
      <p>No tool is configured.</p>
    {:else}
      <ul data-testid="tools-list">
        {#each tools as t (t.kind + t.name)}
          <li data-tool={t.name} data-kind={t.kind}>
            <strong>{t.name}</strong>
            <span>for {t.kind === "diff" ? "comparing" : "merging"}</span>
            {#if t.configured}<Badge value="in use" tone="accent" />{/if}
            {#if t.command}<code>{t.command}</code>{/if}
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</section>

<style>
  section {
    display: grid;
    gap: var(--rt-space-3, 12px);
    padding: var(--rt-space-4, 16px);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: var(--rt-space-2, 8px);
  }
  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--rt-space-2, 8px);
  }
  code {
    font-family: var(--rt-font-mono, monospace);
    font-size: 0.9em;
  }
</style>

<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 8, strand D: the sync cluster of the context bar (docs/wellen/welle-8.md, 7.1):
     `↓3 ↑2 ⟳` and the one action the state asks for. The yellow button is Pull, Push, Resolve or
     Publish; when nothing is to do it is the grey Fetch. A ⚠ appears when the radar sees a
     collision or the server could not be reached; its tooltip says why, no dialog ever does.
     A click on ↓ or ↑ opens the popover (commits, files, plan, preview). After a push the
     cluster offers "Create pull request" for a while. Registered in the `toolbar` region
     (left) by `register.ts`; nothing here writes except through the store's core actions. -->
<script lang="ts">
  import { Button, Icon, tooltip } from "@tailor-kit/ui";
  import { onMount } from "svelte";

  import { syncStoreFor } from "./store.svelte";
  import { shortcutLabel } from "../shortcuts";
  import type { AppState } from "../state/app.svelte";
  import SyncPopover from "./SyncPopover.svelte";
  import { plural } from "./model";

  let { app }: { app: AppState } = $props();
  // The window's store is fixed for the window; the app does not change.
  // svelte-ignore state_referenced_locally
  const store = syncStoreFor(app);

  const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);
  const o = $derived(store.overview);
  const p = $derived(store.primary);
  const busy = $derived(store.busy !== null);
  let root: HTMLDivElement | undefined = $state();

  const KEYS: Record<string, string> = { pull: "pull", push: "push", fetch: "fetch" };
  const key = (kind: string) => (KEYS[kind] ? shortcutLabel(KEYS[kind]!, mac) : "");

  function outside(e: PointerEvent) {
    if (store.popover && root && !root.contains(e.target as Node)) store.popover = null;
  }
  onMount(() => {
    document.addEventListener("pointerdown", outside, true);
    return () => document.removeEventListener("pointerdown", outside, true);
  });

  const open = (side: "in" | "out") => (store.popover = store.popover === side ? null : side);
  const wording = $derived(o?.upstream ? o.upstream : "the server");
</script>

{#if o && p}
  <div class="cluster" bind:this={root} data-testid="sync-cluster" data-state={p.state} data-busy={busy || undefined}>
    {#if o.upstream}
      {#if o.behind > 0}
        <button
          type="button"
          class="count"
          aria-expanded={store.popover === "in" || store.popover === "both"}
          aria-label="{plural(o.behind, 'incoming commit')} from {wording}"
          data-testid="sync-in"
          onclick={() => open("in")}><Icon name="pull" size="sm" /> {o.behind}</button
        >
      {/if}
      {#if o.ahead > 0}
        <button
          type="button"
          class="count"
          aria-expanded={store.popover === "out" || store.popover === "both"}
          aria-label="{plural(o.ahead, 'outgoing commit')} to {wording}"
          data-testid="sync-out"
          onclick={() => open("out")}><Icon name="push" size="sm" /> {o.ahead}</button
        >
      {/if}
    {/if}

    {#if p.kind !== "fetch"}
      <button
        type="button"
        class="refresh"
        aria-label="Fetch"
        data-testid="sync-fetch"
        disabled={busy}
        use:tooltip={{ text: o.fetched_at ? `Fetch ${o.upstream ?? ""}` : "Fetch", shortcut: key("fetch"), describe: false }}
        onclick={() => store.fetch()}><Icon name="sync" size="sm" /></button
      >
    {/if}

    <span class="main" use:tooltip={{ text: p.plan, shortcut: key(p.kind) }}>
      <Button
        variant={p.emphasis ? "primary" : "secondary"}
        size="sm"
        icon={p.kind === "pull" ? "pull" : p.kind === "push" || p.kind === "publish" ? "push" : p.kind === "resolve" ? "merge" : "sync"}
        loading={busy}
        data-testid={p.kind === "fetch" ? "sync-fetch" : "sync-primary"}
        data-kind={p.kind}
        aria-label={p.warning ? `${p.label}. ${p.warning}` : p.label}
        onclick={() => store.run(p.kind)}>{p.label}</Button
      >
    </span>

    {#if p.warning}
      <span class="warning" role="img" aria-label={p.warning} data-testid="sync-warning" use:tooltip={{ text: p.warning, describe: false }}>
        <Icon name="warning" size="sm" />
      </span>
    {/if}

    {#if store.notice}
      <span class="notice" role="status" data-testid="sync-notice">
        {store.notice.text}
        {#if store.notice.pull}
          <Button
            variant="ghost"
            size="sm"
            icon="review"
            data-testid="sync-create-pull"
            onclick={() => {
              const { branch } = store.overview ?? { branch: "" };
              const title = store.notice?.title;
              store.dismissNotice();
              void store.createPull(branch || undefined, title);
            }}>Create pull request</Button
          >
        {/if}
      </span>
    {/if}

    {#if store.popover}
      <SyncPopover {store} />
    {/if}
  </div>
{/if}

<style>
  .cluster {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .count,
  .refresh {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: var(--rt-control-sm, 26px);
    padding: 0 6px;
    border: 1px solid transparent;
    border-radius: var(--rt-radius-md, 6px);
    background: none;
    color: var(--rt-fg);
    font: inherit;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
  }
  .count:hover,
  .refresh:hover:not(:disabled) {
    background: var(--rt-bg-hover);
  }
  .count[aria-expanded="true"] {
    background: var(--rt-bg-selected);
  }
  .count:focus-visible,
  .refresh:focus-visible {
    outline: var(--rt-focus-width, 2px) solid var(--rt-focus, currentColor);
    outline-offset: 1px;
  }
  .refresh:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .warning {
    display: inline-flex;
    color: var(--rt-warn-fg, #a15c00);
  }
  .notice {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-left: 6px;
    color: var(--rt-fg-muted);
    white-space: nowrap;
  }
</style>

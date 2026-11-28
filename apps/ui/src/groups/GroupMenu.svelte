<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The context menu of a group header or a tab, and the small name field for "New group" and
     "Rename" (wave 7, strand B). Escape or a click outside closes it. -->
<script lang="ts">
  import type { AppState } from "../state/app.svelte";
  import type { GroupsController } from "./controller.svelte";
  import { groupOfRepo } from "./model";

  export type Menu =
    | { kind: "group"; id: string; x: number; y: number }
    | { kind: "tab"; id: string; x: number; y: number };

  let { app, ctrl, menu, onclose }: { app: AppState; ctrl: GroupsController; menu: Menu; onclose: () => void } = $props();

  /** The name field: `create` makes a group of the tab, `rename` renames the group. */
  let naming = $state<"create" | "rename" | null>(null);
  let name = $state("");

  const groups = $derived(app.set.groups ?? []);
  const group = $derived(menu.kind === "group" ? groups.find((g) => g.id === menu.id) : undefined);
  const current = $derived(menu.kind === "tab" ? groupOfRepo(app.set, menu.id) : null);

  async function act(run: () => Promise<unknown>) {
    onclose();
    await run();
  }

  /** A group action on the menu's group (the id is read before the menu goes away). */
  function onGroup(run: (id: string) => Promise<unknown>) {
    const id = menu.id;
    return act(() => run(id));
  }

  function assign(target?: string) {
    const id = menu.id;
    return act(() => ctrl.assign(id, target));
  }

  function startNaming(kind: "create" | "rename") {
    name = kind === "rename" ? (group?.name ?? "") : "";
    naming = kind;
  }

  async function submit() {
    const value = name.trim();
    if (value === "") return;
    // `onclose` removes the menu, so the id is read before.
    const id = menu.id;
    if (naming === "create" && menu.kind === "tab") await act(() => ctrl.create(value, [id]));
    else if (naming === "rename" && menu.kind === "group") await act(() => ctrl.rename(id, value));
  }

  const autofocus = (el: HTMLInputElement) => {
    el.focus();
    el.select();
  };

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onkeydown} />
<!-- Clicking outside closes; the keyboard equivalent is Escape. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={onclose} oncontextmenu={(e) => (e.preventDefault(), onclose())}></div>
<div class="menu" role="menu" aria-label={menu.kind === "group" ? "Group" : "Repository group"} data-testid="group-menu" style:left="{menu.x}px" style:top="{menu.y}px">
  {#if naming}
    <form
      onsubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      <input aria-label="Group name" placeholder="Group name" bind:value={name} {@attach autofocus} />
      <button type="submit" disabled={name.trim() === ""}>{naming === "create" ? "Create" : "Rename"}</button>
    </form>
  {:else if menu.kind === "group"}
    <button role="menuitem" onclick={() => onGroup(ctrl.open)}>Open all</button>
    <button role="menuitem" onclick={() => onGroup(ctrl.close)}>Close all</button>
    <button role="menuitem" onclick={() => startNaming("rename")}>Rename…</button>
    <button role="menuitem" onclick={() => onGroup(ctrl.remove)}>Delete group</button>
  {:else}
    {#each groups.filter((g) => g.id !== current?.id) as g (g.id)}
      <button role="menuitem" onclick={() => assign(g.id)}>Move to {g.name}</button>
    {/each}
    <button role="menuitem" onclick={() => startNaming("create")}>New group…</button>
    {#if current}
      <button role="menuitem" onclick={() => assign()}>Remove from {current.name}</button>
    {/if}
  {/if}
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 40;
  }
  .menu {
    position: fixed;
    z-index: 41;
    min-width: 180px;
    display: flex;
    flex-direction: column;
    padding: var(--rt-space-2);
    background: var(--rt-bg-panel);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md);
    box-shadow: var(--rt-shadow-md, 0 4px 14px rgb(0 0 0 / 0.2));
  }
  .menu button {
    border: none;
    background: none;
    text-align: left;
    padding: var(--rt-space-2) var(--rt-space-3);
    border-radius: var(--rt-radius-md);
    color: var(--rt-fg);
  }
  .menu button:hover:not(:disabled) {
    background: var(--rt-bg-hover);
  }
  form {
    display: flex;
    gap: var(--rt-space-2);
  }
  input {
    min-width: 0;
    flex: 1;
  }
</style>

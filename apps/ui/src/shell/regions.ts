// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8 (interface): the contract of the window's zones (docs/wellen/welle-8.md, section 3.1) as
// a register. `AppShell.svelte` and its parts (strand A) only *render* what is registered; every
// other strand and every add-on *registers* into a region and so never edits a shell file it does
// not own. A region with no entries renders nothing: no empty bar, no placeholder, no menu item.
//
// The regions:
// - `toolbar`: items of the context bar, `placement` left (after the branch button) or right.
//   Strand D registers the sync cluster, strand F the sparkle button.
// - `inspector`: tabs of the inspector on the right (Details and Explain are the shell's own;
//   `AppAddons.panels` and `AppAddons.inspectorTabs` arrive here).
// - `sidebar`: extra sections of the sidebar below the references (built-in ones only appear when
//   the repository has them: submodules, worktrees, stacks).
// - `status`: small items of the status bar (`AppAddons.statusItems` arrive here).
// - `main`: the default view of the main area; the first entry (by `order`) whose `when` holds
//   is shown when nothing else is open (dirty working tree: changes, clean: history).
// - `commit-box`: components inside the commit box of the changes view; slot `assist` is the
//   place of the sparkle button (strand C offers the place, strand F fills it).
// - `shortcut`: what a key of `SHORTCUTS` does (strand B dispatches).
// - `palette`: commands of the command palette (`AppAddons.paletteCommands` arrive here).
//
// Rules: an id is unique within its region (a second registration throws, naming the id);
// `order` (default 100, lower first) then registration order decide the sequence; `when` is read
// on every render, so an entry can follow the state of the app; a component never changes the
// repository except through the backend's actions.

import type { Component } from "svelte";

import type { AppAddons, AssistantPanel, StatusItem } from "../addons";
import type { AppState } from "../state/app.svelte";

/** What every region component receives. */
export interface RegionProps {
  app: AppState;
}

/** Common to all entries. */
export interface RegionEntry {
  /** Unique within the region. */
  id: string;
  /** Lower first; default `DEFAULT_ORDER`. */
  order?: number;
  /** Shown only while this holds; default always. */
  when?: (app: AppState) => boolean;
}

export const DEFAULT_ORDER = 100;

export interface ToolbarItem extends RegionEntry {
  /** Left of the middle (after the branch button) or right (with the sparkle, terminal, inspector). */
  placement: "left" | "right";
  /** Accessible name and tooltip. */
  title: string;
  component: Component<RegionProps>;
}

export interface InspectorTab extends RegionEntry {
  title: string;
  /** A semantic icon name of the kit (`Icon`); unknown names get its fallback. */
  icon: string;
  component: Component<RegionProps>;
}

export interface SidebarSection extends RegionEntry {
  title: string;
  component: Component<RegionProps>;
}

export interface MainView extends RegionEntry {
  /** Required here: the first entry whose condition holds is the default view. */
  when: (app: AppState) => boolean;
  component: Component<RegionProps>;
}

/** What a component in the commit box can do with the message. */
export interface CommitBoxProps extends RegionProps {
  message: { get(): string; set(text: string): void };
  /** Repository-relative paths (leading `/`) the commit would contain. */
  paths: string[];
}

export type CommitBoxSlot = "assist";

export interface CommitBoxItem extends RegionEntry {
  slot: CommitBoxSlot;
  title: string;
  component: Component<CommitBoxProps>;
}

export interface ShortcutAction extends RegionEntry {
  /** An id of `SHORTCUTS` (`shortcuts.ts`). */
  id: string;
  /** Return `false` to let the key through (nothing to do right now). */
  run(app: AppState): boolean | void;
}

/** One command of the palette; the palette lists every command of every extension too (the kit's
 *  `gitActions`), these are the ones that are not Git actions. */
export interface PaletteCommand extends RegionEntry {
  title: string;
  /** Heading in the list ("View", "AI", "Maintenance" …). */
  group?: string;
  /** More words that find it. */
  keywords?: string[];
  icon?: string;
  /** An id of `SHORTCUTS`; the palette shows its key. */
  shortcut?: string;
  run(app: AppState): unknown;
}

export interface RegionTypes {
  toolbar: ToolbarItem;
  inspector: InspectorTab;
  sidebar: SidebarSection;
  status: StatusItem & RegionEntry;
  main: MainView;
  "commit-box": CommitBoxItem;
  shortcut: ShortcutAction;
  palette: PaletteCommand;
}

export type RegionName = keyof RegionTypes;

/** The register of one window (`AppState.regions`). Plain TypeScript: a component that reads
 *  `entries` subscribes through `subscribe` and re-reads (or wraps it in a rune). */
export class Regions {
  #regions = new Map<RegionName, RegionTypes[RegionName][]>();
  #listeners = new Set<() => void>();
  #seq = 0;
  #order = new WeakMap<object, number>();

  /** Adds an entry; returns the way to remove it again. */
  register<R extends RegionName>(region: R, entry: RegionTypes[R]): () => void {
    const list = this.#regions.get(region) ?? [];
    if (list.some((e) => e.id === entry.id)) {
      throw new Error(`Add-on conflict: the ${region} id “${entry.id}” is used twice.`);
    }
    this.#order.set(entry, this.#seq++);
    this.#regions.set(region, [...list, entry]);
    this.#emit();
    return () => {
      this.#regions.set(
        region,
        (this.#regions.get(region) ?? []).filter((e) => e !== entry),
      );
      this.#emit();
    };
  }

  /** The entries whose `when` holds, in order. A throwing `when` hides the entry. */
  entries<R extends RegionName>(region: R, app: AppState): RegionTypes[R][] {
    const list = (this.#regions.get(region) ?? []) as RegionTypes[R][];
    return list
      .filter((e) => {
        try {
          return e.when ? e.when(app) : true;
        } catch (err) {
          console.warn(`region ${region}: the condition of ${e.id} failed:`, err);
          return false;
        }
      })
      .sort((a, b) => (a.order ?? DEFAULT_ORDER) - (b.order ?? DEFAULT_ORDER) || (this.#order.get(a) ?? 0) - (this.#order.get(b) ?? 0));
  }

  /** Whether anything is registered in `region` at all, whatever its condition (cheap check for
   *  "render the bar only if"). */
  has(region: RegionName): boolean {
    return (this.#regions.get(region)?.length ?? 0) > 0;
  }

  subscribe(listener: () => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  #emit(): void {
    for (const l of this.#listeners) l();
  }
}

/** The inspector tab of an add-on panel (wave 5 `AssistantPanel`): same id, title, icon, component. */
export function panelTab(panel: AssistantPanel): InspectorTab {
  return { id: panel.id, title: panel.title, icon: panel.icon, component: panel.component };
}

/** Registers what a distribution handed `startApp` (`AppAddons`) into `regions`. Ids that
 *  collide throw, with the same message as every other add-on conflict. */
export function registerAddons(regions: Regions, addons: AppAddons): void {
  for (const item of addons.toolbarItems ?? []) regions.register("toolbar", item);
  for (const panel of addons.panels ?? []) regions.register("inspector", panelTab(panel));
  for (const tab of addons.inspectorTabs ?? []) regions.register("inspector", tab);
  for (const item of addons.statusItems ?? []) regions.register("status", item);
  for (const command of addons.paletteCommands ?? []) regions.register("palette", command);
}

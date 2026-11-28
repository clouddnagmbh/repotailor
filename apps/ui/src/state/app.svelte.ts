// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// App state of the shell: the repository tabs, as the backend last answered them. Every action
// goes through the backend and takes its whole answer; the UI never edits the set itself, so it
// cannot drift from what the core stored.

import type { GitDialog } from "@tailor-kit/git-ui";

import { assertUnique, type AppAddons } from "../addons";
import { BackendError, type Backend } from "../commands/backend";
import type { RepoSet, RepoTab } from "../commands/types";
import { visibleTabs } from "../groups/model";
import { MemoryNavHistory } from "../nav/memory";
import type { NavHistory } from "../nav/types";
import { LayoutState, type SelectOptions, type ShellSelection } from "../shell/layout.svelte";
import { Regions, registerAddons, type RegionName, type RegionTypes } from "../shell/regions";

/** A dialog the Git views asked for; `resolve` answers their `showDialog` call. */
export interface OpenDialog {
  dialog: GitDialog;
  /** Counts dialogs, a key for the dialog host. */
  seq: number;
  resolve: (result: unknown) => void;
}

export class AppState {
  set = $state<RepoSet>({ tabs: [], active: null });
  /** The first answer has arrived. */
  ready = $state(false);
  /** Message of the last failed action, cleared by the next successful one. */
  error = $state<string | null>(null);
  /** Counts reloads of what Git changed underneath; the Git views read again when it grows. */
  reloadCount = $state(0);
  /** The dialog the Git views have open, if any. */
  dialog = $state<OpenDialog | null>(null);
  /** The settings view is open. */
  settingsOpen = $state(false);
  /** The page `openSettings` asked for; `null`: the page of the URL hash or the first. */
  settingsPage = $state<string | null>(null);
  /** A commit message an add-on asked the commit form to show (`setCommitDraft`); the form takes it
   *  once, and only into an empty field. Belongs to the repository that was active when it was set. */
  commitDraft = $state<{ text: string; seq: number } | null>(null);
  /** The register of the window's zones (wave 8); what `addons` brought is in it from the start. */
  readonly regions = new Regions();
  /** The history behind back and forward (wave 8); in memory, never stored. */
  readonly nav: NavHistory = new MemoryNavHistory();
  /** Sidebar, inspector and what the inspector follows (wave 8). */
  readonly layout = new LayoutState();
  /** Bumped when something is registered or unregistered, so `region()` is reactive. */
  #regionsVersion = $state(0);
  #seq = 0;
  readonly activeTab: RepoTab | null = $derived(this.set.tabs.find((t) => t.id === this.set.active) ?? null);

  constructor(
    readonly backend: Backend,
    /** What a distribution hooked in at start (wave 5); empty for the plain app. */
    readonly addons: AppAddons = {},
  ) {
    assertUnique("status item", (addons.statusItems ?? []).map((i) => i.id));
    assertUnique("conflict banner", (addons.conflictBanners ?? []).map((b) => b.id));
    registerAddons(this.regions, addons);
    this.regions.subscribe(() => this.#regionsVersion++);
  }

  /** The entries of `region` whose condition holds, in order; reactive (a component re-reads
   *  when something is registered and when a `when` reads changed state). */
  region<R extends RegionName>(region: R): RegionTypes[R][] {
    void this.#regionsVersion;
    return this.regions.entries(region, this);
  }

  async init(): Promise<void> {
    await this.#run(() => this.backend.tabs.list());
    this.ready = true;
  }

  /** Opens the settings view, on page `pageId` if given (the same as ⌘/Ctrl+, and `#settings/<id>`);
   *  also for pages that add-ons bring (`AppAddons.settingsPages`). An unknown id shows the first page. */
  openSettings = (pageId?: string): void => {
    this.settingsPage = pageId ?? null;
    this.settingsOpen = true;
  };

  /** Offers `text` to the commit form of the active repository. The form shows it only while its
   *  message field is empty and never overwrites what the user typed (the draft is then dropped).
   *  A draft that no form has taken yet stays; a second one keeps the first unless `replace` is
   *  set. An empty `text` withdraws a pending draft. Returns whether `text` is now the pending draft. */
  setCommitDraft = (text: string, options: { replace?: boolean } = {}): boolean => {
    if (text.trim() === "") {
      this.commitDraft = null;
      return false;
    }
    if (this.commitDraft && !options.replace) return false;
    this.commitDraft = { text, seq: ++this.#seq };
    return true;
  };

  /** The commit form took the draft (or had no use for it). */
  takeCommitDraft = (): string | null => {
    const draft = this.commitDraft;
    this.commitDraft = null;
    return draft?.text ?? null;
  };

  /** What is selected now (a commit, a file, a branch or tag); the inspector follows it. The
   *  views and the sidebar call this; it records a stop in `nav` through the shell. */
  get selection(): ShellSelection {
    return this.layout.selection;
  }

  select = (selection: ShellSelection, options?: SelectOptions): void => {
    this.layout.select(selection, options);
  };

  closeSettings = (): void => {
    this.settingsOpen = false;
    this.settingsPage = null;
  };

  pick = () => this.#run(() => this.backend.tabs.pick());
  /** Folders the operating system dropped on the window (the desktop hull calls this): each one
   *  opens as a tab, the last one active. A folder that is no repository shows the usual error. */
  openDropped = async (paths: readonly string[]): Promise<void> => {
    for (const path of paths) await this.open(path);
  };
  open = (path: string) => this.#run(() => this.backend.tabs.open(path));
  activate = (id: string) => this.#run(() => this.backend.tabs.activate(id));
  close = (id: string) => this.#run(() => this.backend.tabs.close(id));
  reorder = (id: string, to: number) => this.#run(() => this.backend.tabs.reorder(id, to));

  /** The views changed the repository (checkout, pull, resolve): everything that cached reads again. */
  reload = async (): Promise<void> => {
    this.reloadCount++;
  };

  /** Shows a dialog of the Git views; resolves with what it passes to `closeDialog` (`undefined`
   *  when closed otherwise). A second dialog replaces the first, which resolves `undefined`. */
  showDialog(dialog: GitDialog): Promise<unknown> {
    this.dialog?.resolve(undefined);
    return new Promise((resolve) => {
      this.dialog = { dialog, seq: ++this.#seq, resolve };
    });
  }

  closeDialog(result?: unknown): void {
    const open = this.dialog;
    this.dialog = null;
    open?.resolve(result);
  }

  /** Activates the tab `offset` places away from the active one, wrapping around. */
  cycle = (offset: number) => {
    // The order on screen (groups as sections, collapsed ones skipped), not the stored order.
    const tabs = visibleTabs(this.set);
    if (tabs.length < 2) return Promise.resolve();
    const i = tabs.findIndex((t) => t.id === this.set.active);
    const next =
      i < 0 ? tabs[offset < 0 ? tabs.length - 1 : 0]! : tabs[(((i + offset) % tabs.length) + tabs.length) % tabs.length]!;
    return this.activate(next.id);
  };

  async #run(call: () => Promise<RepoSet>): Promise<void> {
    try {
      const before = this.set.active;
      this.set = await call();
      if (this.set.active !== before) this.commitDraft = null;
      this.error = null;
    } catch (e) {
      this.error = BackendError.from(e).message;
    }
  }
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 8, "back": feeds the window's history (`AppState.nav`, the in-memory `NavHistory` of the
// interface) with every view that is opened in a tab, and goes back and forward through it. A
// stop is a tab and a view of the kit (`GitViews.current`, `null` = the default view); closing a
// view is a stop too. What is selected inside the graph or a list belongs to the kit's views and
// is not observable from here yet, so `selection` stays empty (the report of wave 8 names the
// missing kit point). Going back reopens a view and never changes a repository.

import { tick } from "svelte";
import type { GitView, GitViews, NavEntry } from "@tailor-kit/git-ui";

import type { AppState } from "../state/app.svelte";

const key = (v: GitView | null) => JSON.stringify(v);

export class Navigator {
  #views: GitViews | null = null;
  #tab: string | null = null;
  /** The stop being reopened: what the observer sees on the way there is not a new stop. */
  #applying: NavEntry | null = null;
  #version = $state(0);
  #known = new Set<string>();

  constructor(readonly app: AppState) {
    app.nav.subscribe(() => this.#version++);
  }

  /** The kit's views of the shell (set by the toolbar item once it is mounted). */
  attach(views: GitViews): void {
    this.#views = views;
  }

  get canBack(): boolean {
    void this.#version;
    return this.#views !== null && this.app.nav.canBack;
  }

  get canForward(): boolean {
    void this.#version;
    return this.#views !== null && this.app.nav.canForward;
  }

  /** The open view or the active tab changed: remember it. */
  observe(current: GitView | null, tab: string | null): void {
    if (this.#applying) {
      if (tab === this.#applying.tab && key(current) === key(this.#applying.view)) this.#applying = null;
      return;
    }
    if (tab === null) return;
    if (tab !== this.#tab) {
      // The shell closes the view of the tab we came from; the new tab starts on its default view.
      this.#tab = tab;
      this.app.nav.record({ tab, view: null, selection: {} });
      return;
    }
    this.app.nav.record({ tab, view: current, selection: {} });
  }

  /** The tabs that are open: the stops of a closed tab are forgotten. */
  tabs(open: readonly string[]): void {
    for (const id of this.#known) if (!open.includes(id)) this.app.nav.forget(id);
    this.#known = new Set(open);
  }

  back = (): Promise<boolean> => this.#go(this.app.nav.back());
  forward = (): Promise<boolean> => this.#go(this.app.nav.forward());

  async #go(entry: NavEntry | undefined): Promise<boolean> {
    const views = this.#views;
    if (!entry || !views) return false;
    this.#applying = entry;
    const settle = setTimeout(() => (this.#applying = null), 800);
    try {
      if (entry.tab !== this.app.set.active) {
        await this.app.activate(entry.tab);
        // The shell closes the views of the tab it left; open ours after that.
        await tick();
        await new Promise((r) => setTimeout(r, 0));
      }
      if (entry.view) views.open(entry.view);
      else views.close();
    } finally {
      clearTimeout(settle);
      this.#applying = null;
    }
    return true;
  }

  /** The mouse's back and forward buttons (4 and 5: `button` 3 and 4). */
  mouse(e: MouseEvent): void {
    if (e.button !== 3 && e.button !== 4) return;
    e.preventDefault();
    if (e.type !== "mouseup" || this.app.dialog || this.app.settingsOpen) return;
    void (e.button === 3 ? this.back() : this.forward());
  }
}

const navigators = new WeakMap<AppState, Navigator>();

/** The one navigator of an app (the toolbar item and the shortcuts share it). */
export function navigatorOf(app: AppState): Navigator {
  let n = navigators.get(app);
  if (!n) navigators.set(app, (n = new Navigator(app)));
  return n;
}

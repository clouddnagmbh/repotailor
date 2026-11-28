// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 8: back and forward through the views of a repository tab. Every tab has its own history
// of what was opened in the main area (`GitViews.current`: the view and its props, such as the
// file of a blame), so a tab switch neither mixes nor loses them. Closing a view is not an entry;
// "Back" with no view open brings the last one back. Which commit is selected inside the graph
// is the kit view's own state and not observable from here (see the report of wave 8): the
// graph is one entry, and `select` is part of it when the view was opened with one.

import type { GitView, GitViews } from "@tailor-kit/git-ui";

import { inTextField } from "../undo/undo-state.svelte";
import type { AppState } from "../state/app.svelte";
import { NavHistory } from "./history";

const key = (v: GitView) => JSON.stringify(v);
const newHistory = () => new NavHistory<GitView>((a, b) => key(a) === key(b));

export class Navigation {
  #histories = new Map<string, NavHistory<GitView>>();
  /** Bumped by every change of a history, so the buttons follow. */
  #version = $state(0);
  #views: GitViews | null = null;
  #tab: string | null = null;

  constructor(readonly app: AppState) {}

  /** The kit's views of the shell (set once by `NavigationHost`). */
  attach(views: GitViews): void {
    this.#views = views;
  }

  #history(): NavHistory<GitView> | undefined {
    const tab = this.app.set.active;
    if (tab === null) return undefined;
    let h = this.#histories.get(tab);
    if (!h) this.#histories.set(tab, (h = newHistory()));
    return h;
  }

  get canBack(): boolean {
    void this.#version;
    const h = this.#history();
    if (!h || !this.#views) return false;
    return this.#views.current === null ? h.size > 0 : h.canBack;
  }

  get canForward(): boolean {
    void this.#version;
    const h = this.#history();
    return !!h && this.#views?.current !== null && h.canForward;
  }

  /** The view changed (or the tab did): remember what is open in the tab it is open in. */
  observe(current: GitView | null, tab: string | null): void {
    if (tab !== this.#tab) {
      // The shell closes the open view of the tab we came from; that is not a step.
      this.#tab = tab;
      return;
    }
    if (current === null || tab === null) return;
    this.#history()?.record(current);
    this.#version++;
  }

  back(): boolean {
    const h = this.#history();
    const views = this.#views;
    if (!h || !views) return false;
    const to = views.current === null ? h.current : h.back();
    if (!to) return false;
    views.open(to);
    this.#version++;
    return true;
  }

  forward(): boolean {
    const h = this.#history();
    if (!h || !this.#views || this.#views.current === null) return false;
    const to = h.forward();
    if (!to) return false;
    this.#views.open(to);
    this.#version++;
    return true;
  }

  /** ⌘[ / ⌘] on macOS, Alt+← / Alt+→ elsewhere; not inside text fields, dialogs or Settings. */
  keydown(e: KeyboardEvent, mac: boolean): boolean {
    if (inTextField(e.target) || this.app.dialog || this.app.settingsOpen) return false;
    let step = 0;
    if (mac && e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey) {
      step = e.key === "[" ? -1 : e.key === "]" ? 1 : 0;
    } else if (!mac && e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey) {
      step = e.key === "ArrowLeft" ? -1 : e.key === "ArrowRight" ? 1 : 0;
    }
    if (step === 0) return false;
    e.preventDefault();
    if (step < 0) this.back();
    else this.forward();
    return true;
  }

  /** The mouse's back and forward buttons (4 and 5: `button` 3 and 4). */
  mouse(e: MouseEvent): boolean {
    if (e.button !== 3 && e.button !== 4) return false;
    e.preventDefault();
    if (e.type === "mouseup" && !this.app.dialog && !this.app.settingsOpen) {
      if (e.button === 3) this.back();
      else this.forward();
    }
    return true;
  }
}

const navigations = new WeakMap<AppState, Navigation>();

/** The one navigation of an app (the host component and the buttons share it). */
export function navigationOf(app: AppState): Navigation {
  let n = navigations.get(app);
  if (!n) {
    n = new Navigation(app);
    navigations.set(app, n);
  }
  return n;
}

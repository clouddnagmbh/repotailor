// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand A: back and forward. The controller turns what the user opens (a view of the
// main area, a selection) into stops of `app.nav` and turns a stop back into the view. It never
// touches a repository: going back reopens a view, nothing more ("previous branch" is a core
// operation and lives elsewhere). Closing a view is "back" (docs/wellen/welle-8.md, section 6).

import { GitViews, type GitView } from "@tailor-kit/git-ui";
import { tick, untrack } from "svelte";

import type { AppState } from "../state/app.svelte";
import type { NavEntry, NavSelection } from "../nav/types";
import type { ShellSelection } from "./layout.svelte";

/** The views of the shell: `close` goes back when there is somewhere to go. */
export class ShellViews extends GitViews {
  /** Return `true` when closing was handled (a step back); `false`: close as usual. */
  onclose: (() => boolean) | null = null;

  override close(): void {
    if (this.onclose?.()) return;
    super.close();
  }

  /** Closes the view without going back (another repository, a step back itself). */
  reset(): void {
    super.close();
  }
}

/** What a view says is selected in it. */
export function selectionOf(view: GitView | null): NavSelection {
  if (!view) return {};
  switch (view.kind) {
    case "file":
    case "blame":
    case "file-history":
      return { path: view.path };
    case "graph":
      return view.select ? { commit: view.select } : {};
    default:
      return {};
  }
}

/** The part of the shell selection a stop remembers. */
export function navSelection(s: ShellSelection): NavSelection {
  const out: NavSelection = {};
  if (s.commit) out.commit = s.commit;
  if (s.path) out.path = s.path;
  if (s.line) out.line = s.line;
  return out;
}

export class NavController {
  #applying = false;
  #tabs = new Set<string>();

  constructor(
    readonly app: AppState,
    readonly views: ShellViews,
  ) {
    views.onclose = () => (app.nav.canBack ? (void this.back(), true) : false);
  }

  /** Call during component initialisation: records every view and selection. */
  bind(): void {
    $effect(() => {
      const tab = this.app.set.active;
      const view = this.views.current ? ($state.snapshot(this.views.current) as GitView) : null;
      const selection = navSelection($state.snapshot(this.app.selection) as ShellSelection);
      untrack(() => {
        if (this.#applying || tab === null) return;
        this.app.nav.record({ tab, view, selection });
      });
    });
    // A view that names a file or a commit makes it the selection (the inspector follows).
    $effect(() => {
      const view = this.views.current ? ($state.snapshot(this.views.current) as GitView) : null;
      untrack(() => {
        if (this.#applying) return;
        const wanted = selectionOf(view);
        if (wanted.path || wanted.commit) this.app.select(wanted);
      });
    });
    // The stops of a repository that was closed are forgotten.
    $effect(() => {
      const open = new Set(this.app.set.tabs.map((t) => t.id));
      untrack(() => {
        for (const id of this.#tabs) if (!open.has(id)) this.app.nav.forget(id);
        this.#tabs = open;
      });
    });
  }

  readonly back = (): Promise<void> => this.#go(() => this.app.nav.back());
  readonly forward = (): Promise<void> => this.#go(() => this.app.nav.forward());

  async #go(step: () => NavEntry | undefined): Promise<void> {
    if (this.#applying) return;
    this.#applying = true;
    try {
      const open = new Set(this.app.set.tabs.map((t) => t.id));
      let entry = step();
      // A stop of a repository that was closed meanwhile is skipped.
      while (entry && !open.has(entry.tab)) entry = step();
      if (!entry) return;
      await this.#show(entry);
    } finally {
      this.#applying = false;
    }
  }

  async #show(entry: NavEntry): Promise<void> {
    if (entry.tab !== this.app.set.active) {
      await this.app.activate(entry.tab);
      // The shell closes the views of the tab it leaves; let that settle before opening ours.
      await tick();
    }
    if (entry.view) this.views.open(structuredClone(entry.view));
    else this.views.reset();
    this.app.select({ ...entry.selection });
    await tick();
  }
}

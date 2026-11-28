// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8: "Back to <branch>". The previous branch of the active repository is read again after
// every reload (a switch ends in one) and when the tab changes; going back is the core's normal
// switch, so the Undo hint of the status bar offers to take it back as for any switch. The offer
// is hidden when there is nothing to go back to: no other branch yet, the previous branch is the
// one checked out, or it was deleted (the core refuses that with the branch's name, so the
// button would only complain).

import { untrack } from "svelte";

import { BackendError } from "../commands/backend";
import type { PreviousBranch } from "../commands/types";
import type { AppState } from "../state/app.svelte";
import { inTextField } from "../undo/undo-state.svelte";

export class BackController {
  /** Where "Back" goes, or `null` when there is nothing to offer. */
  place = $state<PreviousBranch | null>(null);
  busy = $state(false);
  /** The core's reason when going back was refused. */
  refused = $state<string | null>(null);

  constructor(readonly app: AppState) {
    // A switch ends in a reload and another repository has its own previous branch; this holds
    // whether or not the hint is on screen, because the shortcut and the action need it too.
    $effect.root(() => {
      $effect(() => {
        void app.reloadCount;
        void app.set.active;
        untrack(() => void this.refresh());
      });
    });
  }

  /** "Back to main", "Back to 1a2b3c4 (detached)". */
  get label(): string | null {
    const p = this.place;
    return p ? `Back to ${p.name}${p.detached ? " (detached)" : ""}` : null;
  }

  async refresh(): Promise<void> {
    if (!this.app.activeTab) {
      this.place = null;
      return;
    }
    try {
      const [prev, status] = await Promise.all([this.app.backend.back.previous(), this.app.backend.git.status()]);
      const here = status.branch;
      this.place = prev && prev.exists && (prev.detached || prev.target !== here) ? prev : null;
    } catch {
      this.place = null;
    }
  }

  switchBack = async (): Promise<void> => {
    if (!this.place || this.busy) return;
    this.busy = true;
    this.refused = null;
    try {
      await this.app.backend.back.switchBack();
      await this.app.reload();
    } catch (e) {
      this.refused = e instanceof BackendError || e instanceof Error ? e.message : String(e);
      this.app.error = this.refused;
    } finally {
      this.busy = false;
      await this.refresh();
    }
  };

  /** ⌘/Ctrl+Shift+B; not inside text fields or dialogs. */
  keydown(e: KeyboardEvent, mac: boolean): boolean {
    const mod = mac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
    if (!mod || !e.shiftKey || e.altKey || e.key.toLowerCase() !== "b") return false;
    if (inTextField(e.target) || this.app.dialog) return false;
    e.preventDefault();
    void this.switchBack();
    return true;
  }

  #shortcuts = false;

  installShortcuts(target: Window): void {
    if (this.#shortcuts) return;
    this.#shortcuts = true;
    const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);
    target.addEventListener("keydown", (e) => void this.keydown(e, mac));
  }
}

const controllers = new WeakMap<AppState, BackController>();

/** The one controller of an app (status bar, shortcut, action and quick switcher share it). */
export function backController(app: AppState): BackController {
  let c = controllers.get(app);
  if (!c) {
    c = new BackController(app);
    controllers.set(app, c);
  }
  return c;
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 2, strand B: undo and redo of the active repository's operations in the UI. ⌘/Ctrl+Z takes
// back `UndoApi.state().undo`, ⇧⌘Z/Ctrl+Shift+Z takes back `state().redo` (the newest undo);
// inside a text field the keys belong to the field. After every write the status bar shows
// "Undo" with what happened for a few seconds; a stale operation shows its reason instead of
// being taken back (the core refuses it too, changing nothing).

import { BackendError } from "../commands/backend";
import type { UndoState } from "../commands/types";
import { feedbackText } from "../shell/feedback";
import type { AppState } from "../state/app.svelte";

/** How long the hint stays in the status bar. */
export const HINT_MS = 6000;

/** The `GitApi` methods that write (each is one operation in the core). */
const WRITES = [
  "apply",
  "commit",
  "commitStaged",
  "checkout",
  "createBranch",
  "push",
  "pull",
  "resolve",
  "resolveText",
  "stage",
  "unstage",
  "stagePatch",
  "unstagePatch",
  "discardPatch",
  "restoreDiscard",
  "undo",
] as const;

export interface UndoHint {
  /** What happened, plain words. */
  text: string;
  /** What the button does: take it back, do it again, or nothing (only the text). */
  offer: "undo" | "redo" | null;
  /** The text is a refusal (stale, or the core said no). */
  refused: boolean;
}

/** Is the key meant for a text field (or another control that edits text)? */
export function inTextField(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  if (target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement) return true;
  if (target instanceof HTMLInputElement) {
    return !["checkbox", "radio", "button", "submit", "reset", "range", "color", "file"].includes(target.type);
  }
  return false;
}

export class UndoController {
  state = $state<UndoState>({});
  hint = $state<UndoHint | null>(null);
  busy = $state(false);
  #timer: ReturnType<typeof setTimeout> | undefined;
  /** The tab the state is of. */
  #tab: string | null = null;

  constructor(readonly app: AppState) {
    this.#watch();
  }

  /** Every write of the Git views ends with a look at the log (the hint "Undo"). */
  #watch(): void {
    const git = this.app.backend.git as unknown as Record<string, unknown>;
    for (const name of WRITES) {
      const run = git[name];
      if (typeof run !== "function") continue;
      git[name] = async (...args: unknown[]) => {
        const out: unknown = await (run as (...a: unknown[]) => Promise<unknown>).apply(git, args);
        void this.refresh(true);
        return out;
      };
    }
  }

  #show(hint: UndoHint): void {
    this.hint = hint;
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => (this.hint = null), HINT_MS);
  }

  dismiss(): void {
    clearTimeout(this.#timer);
    this.hint = null;
  }

  /** Reads the state again; `announce`: a new operation since the last look shows the hint. */
  async refresh(announce = false): Promise<void> {
    const tab = this.app.set.active;
    if (!tab) {
      this.state = {};
      this.#tab = null;
      return;
    }
    let state: UndoState;
    try {
      state = await this.app.backend.undo.state();
    } catch {
      // No operation log (yet): nothing to offer.
      state = {};
    }
    if (tab !== this.app.set.active) return;
    const before = this.#tab === tab ? this.state.undo?.id : undefined;
    const known = this.#tab === tab;
    this.state = state;
    this.#tab = tab;
    if (announce && known && state.undo && state.undo.id !== before) {
      this.#show({ text: feedbackText(state.undo), offer: "undo", refused: false });
    }
  }

  /** A new tab: the state of that repository, no hint. */
  async switched(): Promise<void> {
    this.dismiss();
    this.#tab = null;
    await this.refresh(false);
  }

  undo = (): Promise<void> => this.#takeBack(false);
  redo = (): Promise<void> => this.#takeBack(true);

  async #takeBack(redo: boolean): Promise<void> {
    if (this.busy || !this.app.set.active) return;
    this.busy = true;
    try {
      await this.refresh(false);
      const op = redo ? this.state.redo : this.state.undo;
      if (!op) {
        this.#show({ text: redo ? "Nothing to redo." : "Nothing to undo.", offer: null, refused: false });
        return;
      }
      if (op.stale) {
        this.#show({ text: `Cannot ${redo ? "redo" : "undo"}: ${op.stale}`, offer: null, refused: true });
        return;
      }
      const r = redo ? await this.app.backend.undo.redo(op.id) : await this.app.backend.undo.undo(op.id);
      await this.app.reload();
      await this.refresh(false);
      this.#show({ text: r.message, offer: redo ? "undo" : "redo", refused: false });
    } catch (e) {
      this.#show({ text: BackendError.from(e).message, offer: null, refused: true });
    } finally {
      this.busy = false;
    }
  }

  #shortcuts = false;

  /** Listens for the shortcuts on `target` (once per app). */
  installShortcuts(target: Window): void {
    if (this.#shortcuts) return;
    this.#shortcuts = true;
    const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);
    target.addEventListener("keydown", (e) => void this.keydown(e, mac));
  }

  /** The shortcuts; `true` when the key was one of them. */
  keydown(e: KeyboardEvent, mac: boolean): boolean {
    const mod = mac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
    if (!mod || e.altKey || e.key.toLowerCase() !== "z") return false;
    if (inTextField(e.target) || this.app.dialog) return false;
    e.preventDefault();
    void (e.shiftKey ? this.redo() : this.undo());
    return true;
  }
}

const controllers = new WeakMap<AppState, UndoController>();

/** The one controller of an app (status bar, shortcuts and the extension share it). */
export function undoController(app: AppState): UndoController {
  let c = controllers.get(app);
  if (!c) {
    c = new UndoController(app);
    controllers.set(app, c);
  }
  return c;
}

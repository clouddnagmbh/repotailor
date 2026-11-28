// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand A: what the window remembers about its own layout and what is selected: sidebar
// and inspector (open or not, width), the inspector's tab, and the selection the inspector
// follows. Layout choices are per-viewer conveniences, so they live in `localStorage` (guarded:
// without storage the shell simply starts with the defaults); nothing here touches a repository.

import type { NavSelection } from "../nav/types";

export const SIDEBAR_WIDTH = { min: 180, max: 420, initial: 248 } as const;
export const INSPECTOR_WIDTH = { min: 280, max: 560, initial: 360 } as const;
export const LAYOUT_KEY = "repotailor.layout";

/** What is selected: a commit, a file, a branch or tag (its full ref). Every field is optional. */
export interface ShellSelection extends NavSelection {
  /** `GitRef.full` of a branch or tag. */
  ref?: string;
}

export const hasSelection = (s: ShellSelection): boolean => Boolean(s.commit || s.path || s.ref);

export interface SelectOptions {
  /** `false`: the view that selected shows the details itself (the commit graph), so the
   *  inspector does not open on its own for this selection. Default `true`. */
  reveal?: boolean;
}

interface Stored {
  sidebar?: boolean;
  sidebarWidth?: number;
  inspector?: boolean | null;
  inspectorWidth?: number;
}

const clamp = (v: unknown, r: { min: number; max: number; initial: number }) =>
  typeof v === "number" && Number.isFinite(v) ? Math.round(Math.min(r.max, Math.max(r.min, v))) : r.initial;

function read(): Stored {
  try {
    const raw = JSON.parse(localStorage.getItem(LAYOUT_KEY) ?? "{}") as unknown;
    return raw && typeof raw === "object" ? (raw as Stored) : {};
  } catch {
    return {};
  }
}

export class LayoutState {
  sidebarOpen = $state(true);
  sidebarWidth = $state<number>(SIDEBAR_WIDTH.initial);
  /** `null`: automatic (open while something is selected); `true`/`false`: the user decided. */
  inspectorChoice = $state<boolean | null>(null);
  inspectorWidth = $state<number>(INSPECTOR_WIDTH.initial);
  /** Id of the inspector tab shown (`details` is the shell's own). */
  inspectorTab = $state("details");
  /** What the inspector follows. */
  selection = $state<ShellSelection>({});
  /** Whether the current selection opens the inspector on its own (see `SelectOptions`). */
  revealSelection = $state(true);

  constructor(storage = true) {
    if (!storage) return;
    const s = read();
    if (typeof s.sidebar === "boolean") this.sidebarOpen = s.sidebar;
    this.sidebarWidth = clamp(s.sidebarWidth, SIDEBAR_WIDTH);
    if (typeof s.inspector === "boolean") this.inspectorChoice = s.inspector;
    this.inspectorWidth = clamp(s.inspectorWidth, INSPECTOR_WIDTH);
  }

  /** The inspector is shown: by choice, else while something is selected. */
  get inspectorOpen(): boolean {
    return this.inspectorChoice ?? (this.revealSelection && hasSelection(this.selection));
  }

  toggleSidebar = (): void => {
    this.sidebarOpen = !this.sidebarOpen;
    this.#save();
  };

  /** ⌘I: closes an open inspector, opens a closed one (on `tab` if given). */
  toggleInspector = (tab?: string): void => {
    if (tab !== undefined && !this.inspectorOpen) this.inspectorTab = tab;
    this.inspectorChoice = !this.inspectorOpen;
    this.#save();
  };

  showInspector = (tab?: string): void => {
    if (tab !== undefined) this.inspectorTab = tab;
    this.inspectorChoice = true;
    this.#save();
  };

  setSidebarWidth = (w: number): void => {
    this.sidebarWidth = clamp(w, SIDEBAR_WIDTH);
    this.#save();
  };

  setInspectorWidth = (w: number): void => {
    this.inspectorWidth = clamp(w, INSPECTOR_WIDTH);
    this.#save();
  };

  select = (selection: ShellSelection, options: SelectOptions = {}): void => {
    this.selection = selection;
    this.revealSelection = options.reveal ?? true;
  };

  #save(): void {
    try {
      const stored: Stored = {
        sidebar: this.sidebarOpen,
        sidebarWidth: this.sidebarWidth,
        inspector: this.inspectorChoice,
        inspectorWidth: this.inspectorWidth,
      };
      localStorage.setItem(LAYOUT_KEY, JSON.stringify(stored));
    } catch {
      // No storage (private window, blocked): the layout lasts for this window only.
    }
  }
}

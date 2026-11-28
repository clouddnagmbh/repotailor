// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 2, strand B: ⌘/Ctrl+Z and ⇧⌘Z/Ctrl+Shift+Z on Git operations (not inside text fields), the
// "Undo" hint after each operation (`undo/UndoHint.svelte`, in the status bar), and the same two
// as actions on the repository, named after what they take back.

import type { ExtensionAction, GitExtension } from "@tailor-kit/git-ui";

import { undoController } from "../undo/undo-state.svelte";
import type { ExtensionDeps } from "./index";

/** Short enough for a menu. */
function short(text: string): string {
  const t = text.replace(/\.$/, "");
  return t.length > 48 ? `${t.slice(0, 47)}…` : t;
}

export function undoExtension(deps: ExtensionDeps): GitExtension | null {
  const undo = undoController(deps.app);
  if (typeof window !== "undefined") undo.installShortcuts(window);
  return {
    id: "undo",
    gitActions(_ctx, target): readonly ExtensionAction[] {
      if (target.kind !== "repository") return [];
      const out: ExtensionAction[] = [];
      const { undo: last, redo: back } = undo.state;
      if (last) out.push({ id: "undo", label: `Undo: ${short(last.summary)}`, icon: "undo", run: undo.undo });
      if (back) out.push({ id: "redo", label: `Redo: ${short(back.summary.replace(/^Undid: /, ""))}`, icon: "redo", run: undo.redo });
      return out;
    },
  };
}

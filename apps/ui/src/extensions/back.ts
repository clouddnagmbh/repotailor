// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 8: "Back to <branch>" as an action on the repository and the shortcut ⌘/Ctrl+Shift+B;
// the status bar hint is `back/BackHint.svelte`, the quick switcher entry `back/entries.ts`.

import type { ExtensionAction, GitExtension } from "@tailor-kit/git-ui";

import { backController } from "../back/back-state.svelte";
import type { ExtensionDeps } from "./index";

export function backExtension(deps: ExtensionDeps): GitExtension | null {
  const back = backController(deps.app);
  if (typeof window !== "undefined") back.installShortcuts(window);
  return {
    id: "back",
    gitActions(_ctx, target): readonly ExtensionAction[] {
      const label = back.label;
      if (target.kind !== "repository" || !label) return [];
      return [{ id: "back", label, icon: "chevron-left", run: back.switchBack }];
    },
  };
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, "back": registers what the window needs into its regions (the shell files are not
// touched): the hint "Back to <branch>" (`status`) and the same as a command (`palette`); plus the
// action "Back to <branch>" on the repository (a kit extension) and ⌘/Ctrl+Shift+B. The history of
// the views (buttons, ⌘[ ⌘], mouse buttons) is the shell's (`shell/nav-controller.svelte.ts`).

import type { ExtensionAction, GitExtension } from "@tailor-kit/git-ui";

import { backController } from "../back/back-state.svelte";
import BackHint from "../back/BackHint.svelte";
import type { ExtensionDeps } from "./index";

export function backExtension(deps: ExtensionDeps): GitExtension | null {
  const { app } = deps;
  const back = backController(app);
  if (typeof window !== "undefined") back.installShortcuts(window);

  app.regions.register("status", { id: "back-to-branch", order: 20, component: BackHint });
  app.regions.register("palette", {
    id: "back-to-branch",
    title: "Back to the previous branch",
    group: "Branch",
    keywords: ["previous", "switch", "return", "checkout -"],
    icon: "chevron-left",
    when: () => back.label !== null,
    run: () => back.switchBack(),
  });

  return {
    id: "back",
    gitActions(_ctx, target): readonly ExtensionAction[] {
      const label = back.label;
      if (target.kind !== "repository" || !label) return [];
      return [{ id: "back", label, icon: "chevron-left", run: back.switchBack }];
    },
  };
}

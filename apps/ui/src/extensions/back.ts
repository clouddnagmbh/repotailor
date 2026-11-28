// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 8, "back": registers what the window needs into its regions (the shell files are not
// touched): the history buttons (`toolbar`, left), the keys `nav-back` and `nav-forward`
// (`shortcut`), the hint "Back to <branch>" (`status`) and the same as a command (`palette`);
// plus the action "Back to <branch>" on the repository (a kit extension) and ⌘/Ctrl+Shift+B.

import type { ExtensionAction, GitExtension } from "@tailor-kit/git-ui";

import { backController } from "../back/back-state.svelte";
import BackHint from "../back/BackHint.svelte";
import NavButtons from "../navigation/NavButtons.svelte";
import { navigatorOf } from "../navigation/navigator.svelte";
import type { ExtensionDeps } from "./index";

export function backExtension(deps: ExtensionDeps): GitExtension | null {
  const { app } = deps;
  const back = backController(app);
  const nav = navigatorOf(app);
  if (typeof window !== "undefined") back.installShortcuts(window);

  app.regions.register("toolbar", { id: "nav", placement: "left", title: "History", order: 10, component: NavButtons });
  app.regions.register("shortcut", { id: "nav-back", run: () => void nav.back() });
  app.regions.register("shortcut", { id: "nav-forward", run: () => void nav.forward() });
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

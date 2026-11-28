// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 7, strand A: the built-in terminal (the bottom area, Ctrl+` and the entry in the status bar
// once it is switched on in the settings). The panel and the status bar entry are mounted by the
// shell (`terminal/TerminalDock.svelte`, `terminal/TerminalStatus.svelte`); this extension adds
// the action at the repository. While the terminal is off it adds nothing.

import type { GitExtension } from "@tailor-kit/git-ui";

import { terminalSettings, terminalStore } from "../terminal/terminal-state.svelte";
import type { ExtensionDeps } from "./index";

export function terminalExtension({ app }: ExtensionDeps): GitExtension | null {
  const store = terminalStore(app);
  return {
    id: "terminal",
    gitActions: (_ctx, target) => {
      if (target.kind !== "repository" || !terminalSettings.enabled) return [];
      return [{ id: "terminal", label: "Terminal", icon: "code", run: () => void store.toggle() }];
    },
  };
}

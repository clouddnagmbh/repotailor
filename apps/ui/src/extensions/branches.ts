// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand B: the branch switcher (⌘B). It registers the key, a palette entry and nothing
// else: the sidebar and the graph (strand A and C) open it with `openBranchSwitcher`, and
// "Switch branch" in the sidebar, a double click on a branch and a branch pill of the graph are
// the same `switch` action the switcher runs. The overlay mounts itself.

import type { GitExtension } from "@tailor-kit/git-ui";

import { branchSwitcherFor } from "../branches";
import type { ExtensionDeps } from "./index";

const registered = new WeakSet<object>();

export function branchesExtension(deps: ExtensionDeps): GitExtension | null {
  const ctl = branchSwitcherFor(deps.app, { views: deps.views, host: deps.host });
  // Once per window, though the shell may build its host again.
  if (!registered.has(deps.app)) {
    registered.add(deps.app);
    deps.app.regions.register("shortcut", {
      id: "branch-switcher",
      run: (app) => {
        if (!app.activeTab) return false;
        ctl.toggle();
      },
    });
    deps.app.regions.register("palette", {
      id: "core-switch-branch",
      title: "Switch branch…",
      group: "Branches",
      keywords: ["checkout", "branch", "previous", "remote", "tracking"],
      icon: "branch",
      shortcut: "branch-switcher",
      when: (app) => app.activeTab !== null,
      run: () => void ctl.show(),
    });
  }
  return null;
}

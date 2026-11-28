// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import type { AppState } from "../state/app.svelte";
import { mountOverlay } from "../palette/mount";
import BranchSwitcherView from "./BranchSwitcher.svelte";
import { BranchSwitcher, type SwitcherDeps } from "./controller.svelte";

const controllers = new WeakMap<AppState, BranchSwitcher>();

/** The branch switcher of this window; the first call mounts its overlay. A remounted shell
 *  hands in its new views and host, the controller keeps its state. */
export function branchSwitcherFor(app: AppState, deps: SwitcherDeps): BranchSwitcher {
  let ctl = controllers.get(app);
  if (ctl) {
    ctl.bind(deps);
    return ctl;
  }
  ctl = new BranchSwitcher(app, deps);
  controllers.set(app, ctl);
  mountOverlay(BranchSwitcherView, { ctl });
  return ctl;
}

/** Opens the switcher (optionally with something typed already). */
export function openBranchSwitcher(app: AppState, initial = ""): void {
  const ctl = controllers.get(app);
  if (ctl) void ctl.show(initial);
}

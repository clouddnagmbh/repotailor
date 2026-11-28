// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Entry of the shared UI. A shell (apps/desktop, apps/dev) builds its backend and calls startApp.

import { mount } from "svelte";

import type { AppAddons } from "./addons";
import type { Backend } from "./commands/backend";
import AppShell from "./shell/AppShell.svelte";
import { AppState } from "./state/app.svelte";
import "@tailor-kit/ui/styles/tokens.css";
import "@tailor-kit/ui/styles/base.css";
import "./styles/app.css";

export type { Backend, RepositoryTabsApi } from "./commands/backend";
export { BackendError } from "./commands/backend";
export type { AppAddons, AssistantPanel, ConflictBanner, ConflictBannerContent, StatusItem } from "./addons";
export type {
  CommitBoxItem,
  CommitBoxProps,
  InspectorTab,
  MainView,
  PaletteCommand,
  RegionProps,
  Regions,
  ShortcutAction,
  SidebarSection,
  ToolbarItem,
} from "./shell/regions";
export type { NavEntry, NavHistory, NavSelection } from "./nav/types";
export type { ExtensionDeps } from "./extensions";
export type { RebasePlanProposal, RebasePlanSource } from "./rebase/source";
export type { SettingsPage } from "./settings/pages";
export type { AppError, RepoSet, RepoTab } from "./commands/types";
export { AppState } from "./state/app.svelte";
export { createGitHost, RPT_BRAND } from "./state/git-host";

/** Resolves in the first task after the next animation frame: the shell is painted and its main
 *  thread accepts input. Deliberately no timeout: a hidden window renders no frames, so the
 *  measurement never mistakes a timer for a frame. Without `requestAnimationFrame` (unit tests)
 *  it resolves after a task. */
export function afterFirstFrame(): Promise<void> {
  return new Promise((resolve) => {
    const raf = globalThis.requestAnimationFrame;
    if (typeof raf !== "function") {
      setTimeout(resolve, 0);
      return;
    }
    raf(() => setTimeout(resolve, 0));
  });
}

/** Mounts the app into `target` on `backend` and loads the stored tabs after the first frame
 *  (the desktop app marks `cold_start` at that call, scripts/perf/desktop.mjs). `addons` hooks more
 *  into the app (wave 5); an extension id used twice throws here. */
export function startApp(target: HTMLElement, backend: Backend, addons?: AppAddons): AppState {
  const app = new AppState(backend, addons);
  mount(AppShell, { target, props: { app } });
  void afterFirstFrame().then(() => app.init());
  return app;
}

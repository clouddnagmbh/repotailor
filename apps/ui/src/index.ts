// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Entry of the shared UI. A shell (apps/desktop, apps/dev) builds its backend and calls startApp.

import { mount } from "svelte";

import type { Backend } from "./commands/backend";
import AppShell from "./shell/AppShell.svelte";
import { AppState } from "./state/app.svelte";
import "./styles/tokens.css";

export type { Backend, RepositoryTabsApi } from "./commands/backend";
export { BackendError } from "./commands/backend";
export type { AppError, RepoSet, RepoTab } from "./commands/types";
export { AppState } from "./state/app.svelte";

/** Mounts the app into `target` on `backend` and loads the stored tabs. */
export function startApp(target: HTMLElement, backend: Backend): AppState {
  const app = new AppState(backend);
  mount(AppShell, { target, props: { app } });
  void app.init();
  return app;
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// What links and "Open in RepoTailor" ask the window for (wave 7, strand D). `repotailor://open`
// opens or activates the tab of the folder; `repotailor://clone` opens the clone dialog with the
// address filled in and stops there: the user confirms with the button, and the target folder is
// asked as always. A link never starts a clone and never changes anything else by itself.

import { BackendError } from "../commands/backend";
import type { DeepLink } from "../commands/types";
import CloneDialog from "../shell/CloneDialog.svelte";
import { WorkspaceState } from "../shell/workspace.svelte";
import type { AppState } from "../state/app.svelte";

export class OpenLinks {
  #stop: (() => void) | null = null;
  #cleanup: (() => void) | null = null;

  constructor(readonly app: AppState) {}

  /** Acts on one call. A folder that is no working tree shows in the status line like any failed open. */
  handle = async (link: DeepLink): Promise<void> => {
    if (link.kind === "open") {
      await this.app.open(link.path);
      return;
    }
    void this.app.showDialog({
      title: "Clone repository",
      width: 520,
      component: CloneDialog,
      props: { ws: new WorkspaceState(this.app), url: link.url },
    });
  };

  /** Starts listening once the tabs are loaded (the queue is read then, so a call from the
   *  start of the app lands after the stored tabs). */
  start(): void {
    if (this.#cleanup) return;
    this.#cleanup = $effect.root(() => {
      $effect(() => {
        if (!this.app.ready || this.#stop) return;
        void this.#listen();
      });
    });
  }

  async #listen(): Promise<void> {
    const api = this.app.backend.open;
    this.#stop = api.onLink((link) => void this.handle(link));
    try {
      for (const link of await api.takePending()) await this.handle(link);
    } catch (e) {
      this.app.error = BackendError.from(e).message;
    }
  }

  stop(): void {
    this.#stop?.();
    this.#stop = null;
    this.#cleanup?.();
    this.#cleanup = null;
  }
}

const started = new WeakMap<AppState, OpenLinks>();

/** The one `OpenLinks` of an app, started on first use. */
export function openLinks(app: AppState): OpenLinks {
  let links = started.get(app);
  if (!links) {
    links = new OpenLinks(app);
    started.set(app, links);
    links.start();
  }
  return links;
}

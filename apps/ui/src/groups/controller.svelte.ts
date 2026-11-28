// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The group actions of the tab bar (wave 7, strand B): every call answers the whole `RepoSet`,
// which becomes the app's set; a refusal shows as the app's error and changes nothing.

import { BackendError } from "../commands/backend";
import type { AppState } from "../state/app.svelte";

export class GroupsController {
  constructor(private readonly app: AppState) {}

  async #run(call: () => Promise<AppState["set"]>): Promise<void> {
    try {
      this.app.set = await call();
      this.app.error = null;
    } catch (e) {
      this.app.error = BackendError.from(e).message;
    }
  }

  create = (name: string, repos: string[]) => this.#run(() => this.app.backend.groups.create(name, repos));
  rename = (id: string, name: string) => this.#run(() => this.app.backend.groups.rename(id, name));
  /** Into `group` (at `to`), or out of every group without `group`. */
  assign = (repo: string, group?: string, to?: number) =>
    this.#run(() => this.app.backend.groups.assign(repo, group, to));
  collapse = (id: string, collapsed: boolean) => this.#run(() => this.app.backend.groups.collapse(id, collapsed));
  remove = (id: string) => this.#run(() => this.app.backend.groups.remove(id));
  open = (id: string) => this.#run(() => this.app.backend.groups.open(id));
  close = (id: string) => this.#run(() => this.app.backend.groups.close(id));
}

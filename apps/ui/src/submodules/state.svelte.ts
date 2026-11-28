// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand D: what the sidebar section and the view show of the active repository's
// submodules, sparse checkout and worktrees. Every write goes through the backend (one operation
// each, with undo), then the app reloads so every view reads again.

import { BackendError } from "../commands/backend";
import type { OperationResult, SubmoduleInfo, SubmoduleState } from "../commands/types";
import type { AppState } from "../state/app.svelte";

/** A submodule with its depth below the repository (nested ones follow their parent). */
export interface SubmoduleRow {
  info: SubmoduleInfo;
  depth: number;
}

export function flatten(list: SubmoduleInfo[], depth = 0): SubmoduleRow[] {
  return list.flatMap((info) => [{ info, depth }, ...flatten(info.nested ?? [], depth + 1)]);
}

/** The word the sidebar shows for a state ("new commits" as in Git's status). */
export function stateLabel(state: SubmoduleState): string {
  switch (state) {
    case "uninitialized":
      return "not initialized";
    case "current":
      return "up to date";
    case "other-commit":
      return "new commits";
    case "modified":
      return "modified";
    case "conflict":
      return "conflict";
  }
}

/** The folder of a submodule at `path` (repository path with `/`) inside the working tree `root`. */
export function folderOf(root: string, path: string): string {
  const sep = root.includes("\\") && !root.includes("/") ? "\\" : "/";
  return root.replace(/[\\/]+$/, "") + path.split("/").join(sep);
}

export function message(e: unknown): string {
  if (e instanceof BackendError) return e.message;
  return e instanceof Error ? e.message : String(e);
}

export class SubmodulesStore {
  list = $state<SubmoduleInfo[]>([]);
  error = $state<string | null>(null);
  /** The answer of the last write (its message), or why it was refused. */
  notice = $state<{ text: string; tone: "ok" | "danger" } | null>(null);
  busy = $state(false);
  #loaded = "";

  constructor(readonly app: AppState) {}

  readonly rows: SubmoduleRow[] = $derived(flatten(this.list));

  /** Reads again when the tab or the reload count changed. */
  async load(force = false): Promise<void> {
    const key = `${this.app.activeTab?.id ?? ""}#${this.app.reloadCount}`;
    if (!force && key === this.#loaded) return;
    this.#loaded = key;
    if (!this.app.activeTab) {
      this.list = [];
      return;
    }
    try {
      this.list = await this.app.backend.submodules.list();
      this.error = null;
    } catch (e) {
      this.list = [];
      this.error = message(e);
    }
  }

  /** Runs a write; the app reloads afterwards (also after a refusal, nothing changed then). */
  async write(run: () => Promise<OperationResult | unknown>): Promise<boolean> {
    this.busy = true;
    try {
      const done = await run();
      const text = done && typeof done === "object" && "message" in done ? String((done as OperationResult).message) : "Done";
      this.notice = { text, tone: "ok" };
      await this.app.reload();
      return true;
    } catch (e) {
      this.notice = { text: message(e), tone: "danger" };
      return false;
    } finally {
      this.busy = false;
    }
  }

  open(info: SubmoduleInfo): Promise<void> {
    const root = this.app.activeTab?.id ?? "";
    return this.app.open(folderOf(root, info.path));
  }

  initialize(info: SubmoduleInfo): Promise<boolean> {
    return this.write(() => this.app.backend.submodules.update({ paths: [info.path], init: true, recursive: true }));
  }

  updateAll(): Promise<boolean> {
    return this.write(() => this.app.backend.submodules.update({ init: true, recursive: true }));
  }

  commitPointer(info: SubmoduleInfo): Promise<boolean> {
    const name = info.path.replace(/^\//, "");
    return this.write(() => this.app.backend.submodules.commitPointer([info.path], `Update the submodule ${name}`));
  }
}

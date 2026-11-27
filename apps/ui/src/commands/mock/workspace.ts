// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `WorkspaceApi` (wave 1, strand C): a summary per tab from the mock Git, no worktrees.
// Clone and init are refused until the strand fills this in.

import type { GitApi } from "@tailor-kit/git-ui/api";

import { BackendError, type WorkspaceApi } from "../backend";
import type { SyncSettings } from "../types";

const refuse = (what: string) => (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", `${what} is not available yet (wave 1, strand C)`));

export class MockWorkspace implements WorkspaceApi {
  #settings: SyncSettings = { background_fetch: true, interval_secs: 300 };

  constructor(private readonly git: Pick<GitApi, "status">) {}

  summary: WorkspaceApi["summary"] = async (id) => {
    const s = await this.git.status();
    return { id, branch: s.branch, upstream: s.upstream, ahead: s.ahead, behind: s.behind, changes: s.files.length };
  };
  worktrees: WorkspaceApi["worktrees"] = async () => [];
  syncSettings: WorkspaceApi["syncSettings"] = async () => ({ ...this.#settings });
  setSyncSettings: WorkspaceApi["setSyncSettings"] = async (settings) => {
    this.#settings = { ...settings, interval_secs: Math.max(60, settings.interval_secs) };
    return { ...this.#settings };
  };
  clone: WorkspaceApi["clone"] = refuse("repos_clone");
  init: WorkspaceApi["init"] = refuse("repos_init");
}

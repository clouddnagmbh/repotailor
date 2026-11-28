// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `WorkspaceApi` (wave 1, strand C): a summary per tab (from the mock Git unless the
// scenario says otherwise), worktrees, recent repositories, clone and init that open a new tab.

import type { GitApi } from "@tailor-kit/git-ui/api";

import { BackendError, type WorkspaceApi } from "../backend";
import type { MockOptions, MockTabs } from "../mock";
import type { RepoTab, SyncSettings, WorktreeInfo } from "../types";

const HEAD = "1111111111111111111111111111111111111111";
const HOME = "/Users/dev";
const SRC = `${HOME}/src`;

/** The default folder name of a clone (the kit's `clone_folder_name`). */
export function cloneFolderName(url: string): string {
  const last = url.trim().replace(/[/\\]+$/, "").split(/[/\\:]/).pop() ?? "";
  const name = last.endsWith(".git") ? last.slice(0, -4) : last;
  return name === "" || name === "." || name === ".." ? "repository" : name;
}

const tabOf = (path: string): RepoTab => ({
  id: path,
  name: path.split("/").pop() ?? path,
  location: path.startsWith(HOME) ? `~${path.slice(HOME.length)}` : path,
  linked: false,
});

export class MockWorkspace implements WorkspaceApi {
  #settings: SyncSettings = { background_fetch: true, interval_secs: 300 };
  #created = 0;
  readonly #summaries: NonNullable<MockOptions["summaries"]>;
  #issues: string[];

  constructor(
    private readonly git: Pick<GitApi, "status">,
    private readonly tabs: MockTabs,
    options: MockOptions = {},
  ) {
    this.#summaries = { ...options.summaries };
    this.#issues = [...(options.fetchIssues ?? [])];
  }

  summary: WorkspaceApi["summary"] = async (id) => {
    const s = await this.git.status();
    return {
      id,
      branch: s.branch,
      upstream: s.upstream,
      ahead: s.ahead,
      behind: s.behind,
      changes: s.files.length,
      ...this.#summaries[id],
    };
  };

  /** The main working tree and, for requesttailor, its linked review worktree. */
  worktrees: WorkspaceApi["worktrees"] = async (id) => {
    const main: WorktreeInfo = { path: id, branch: "main", head: HEAD, main: true, locked: false, missing: false };
    if (id !== `${SRC}/requesttailor`) return [main];
    return [
      main,
      { path: `${SRC}/requesttailor-review`, branch: "review/pr-12", head: HEAD, main: false, locked: false, missing: false },
      { path: `${SRC}/requesttailor-old`, head: HEAD, main: false, locked: true, missing: true },
    ];
  };

  recent: WorkspaceApi["recent"] = async () => this.tabs.history;
  fetchIssues: WorkspaceApi["fetchIssues"] = async () => this.#issues.map((id) => ({ id, message: "cannot fetch from example.org: could not resolve host" }));

  syncSettings: WorkspaceApi["syncSettings"] = async () => ({ ...this.#settings });
  setSyncSettings: WorkspaceApi["setSyncSettings"] = async (settings) => {
    this.#settings = { ...settings, interval_secs: Math.max(60, settings.interval_secs) };
    return { ...this.#settings };
  };

  clone: WorkspaceApi["clone"] = async (request) => {
    const url = request.url.trim();
    if (url === "") throw new BackendError("invalid", "enter the address or the folder of a repository");
    const name = request.name?.trim() || cloneFolderName(url);
    if (/[/\\]/.test(name)) throw new BackendError("invalid", `"${name}" is not a folder name: leave out slashes`);
    if (/\.invalid(\/|:|$)/.test(url)) throw new BackendError("git", `cannot fetch from ${url}: could not resolve host`);
    const path = `${request.parent?.trim() || SRC}/${name}`;
    this.tabs.addKnown(tabOf(path));
    return this.tabs.open(path);
  };

  init: WorkspaceApi["init"] = async () => {
    const path = `${SRC}/new-repository${this.#created === 0 ? "" : `-${this.#created + 1}`}`;
    this.#created++;
    this.tabs.addKnown(tabOf(path));
    return this.tabs.open(path);
  };
}

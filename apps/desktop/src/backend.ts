// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// The Backend on Tauri commands. Every command is registered three times on the Rust side
// (src-tauri/build.rs, `generate_handler!` in src-tauri/src/lib.rs, capabilities/default.json);
// backend.test.ts checks that those three and COMMANDS below are the same list.

import type { GitApi } from "@tailor-kit/git-ui/api";
import { BackendError, type Backend, type RepositoryTabsApi } from "@gittailor/ui/backend";

/** The read operations of the real Git core (`gt_app::git::read`), one command each. They act on
 *  the active tab; wave 0 has no command that writes. */
export const GIT_COMMANDS = [
  "git_status",
  "git_diff",
  "git_log",
  "git_branches",
  "git_rev_parse",
  "git_show",
  "git_file_log",
  "git_graph",
  "git_refs",
  "git_changes",
  "git_file_diff",
  "git_remotes",
  "git_stashes",
  "git_last_action",
  "git_working_copy",
  "git_file_tree",
  "git_blob",
  "git_blame",
  "git_search_history",
  "git_reflog",
  "git_commit_info",
] as const;

export const COMMANDS = [
  "tabs_list",
  "tabs_pick",
  "tabs_open",
  "tabs_activate",
  "tabs_close",
  "tabs_reorder",
  ...GIT_COMMANDS,
] as const;

export type Command = (typeof COMMANDS)[number];
export type Invoke = (cmd: Command, args?: Record<string, unknown>) => Promise<unknown>;

/** The `GitApi` methods that change a repository: refused until their wave brings the plan, the
 *  backup point and the undo every such action needs (product principle 3). */
const WRITES: ReadonlySet<string> = new Set([
  "commit",
  "checkout",
  "createBranch",
  "push",
  "pull",
  "resolve",
  "init",
  "clone",
  "setIdentity",
  "setCredentials",
  "deleteCredentials",
  "apply",
  "undo",
  "resolveText",
  "stage",
  "unstage",
  "stagePatch",
  "unstagePatch",
  "discardPatch",
  "commitStaged",
  "writeTree",
  "writeCommit",
  "pick",
]);

/** What is not implemented rejects with a clear message; the real app never shows made-up data.
 *  The optional methods stay absent so the views do not offer what is not there. */
function refusing<T extends object>(part: string, implemented: Partial<T>, optional: readonly string[] = []): T {
  return new Proxy(implemented as T, {
    get(target, name, receiver) {
      if (typeof name !== "string" || name === "then" || optional.includes(name)) return undefined;
      if (name in target) return Reflect.get(target, name, receiver);
      const message = WRITES.has(name)
        ? `GitTailor does not change repositories yet (${part}.${name}): writing comes with plan, backup point and undo in a later wave.`
        : `Not available yet (${part}.${name}).`;
      return () => Promise.reject(new BackendError("shell", message));
    },
  });
}

export class TauriBackend implements Backend {
  readonly kind = "tauri" as const;
  readonly tabs: RepositoryTabsApi;
  readonly git: Backend["git"];
  readonly repositories = refusing<Backend["repositories"]>("repositories", {}, ["openPath"]);
  readonly review = refusing<Backend["review"]>("review", {});

  constructor(invoke: Invoke) {
    const call = async <T>(cmd: Command, args?: Record<string, unknown>): Promise<T> => {
      try {
        return (await invoke(cmd, args)) as T;
      } catch (e) {
        throw BackendError.from(e);
      }
    };
    this.tabs = {
      list: () => call("tabs_list"),
      pick: () => call("tabs_pick"),
      open: (path) => call("tabs_open", { path }),
      activate: (id) => call("tabs_activate", { id }),
      close: (id) => call("tabs_close", { id }),
      reorder: (id, to) => call("tabs_reorder", { id, to }),
    };
    const reads: Partial<GitApi> = {
      status: () => call("git_status"),
      diff: (path) => call("git_diff", { path }),
      log: (limit) => call("git_log", { limit }),
      branches: () => call("git_branches"),
      revParse: (rev) => call("git_rev_parse", { rev }),
      show: (rev, path) => call("git_show", { rev, path }),
      fileLog: (path, limit) => call("git_file_log", { path, limit }),
      graph: (query) => call("git_graph", { query }),
      refs: () => call("git_refs"),
      changes: (from, to) => call("git_changes", { from, to }),
      fileDiff: (from, to, path) => call("git_file_diff", { from, to, path }),
      remotes: () => call("git_remotes"),
      stashes: () => call("git_stashes"),
      lastAction: () => call("git_last_action"),
      workingCopy: () => call("git_working_copy"),
      fileTree: (rev, dir) => call("git_file_tree", { rev, dir }),
      blob: (rev, path) => call("git_blob", { rev, path }),
      blame: (rev, path) => call("git_blame", { rev, path }),
      searchHistory: (query) => call("git_search_history", { query }),
      reflog: (name, limit) => call("git_reflog", { name, limit }),
      commitInfo: (rev) => call("git_commit_info", { rev }),
    };
    this.git = refusing<Backend["git"]>("git", reads, ["pickRepository"]);
  }
}

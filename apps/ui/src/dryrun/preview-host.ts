// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The Git host the kit's graph view sees inside a dry-run preview (wave 2, strand C): its graph
// and refs are the dry run's result (`DryRun.graph`), the commits that exist only in the dry run
// show the dry run's files and diffs, and everything that would write is refused (accept the dry
// run first). The views it opens (compare, diff) stay inside the preview.

import type { GitHost } from "@tailor-kit/git-ui";
import type { GitApi } from "@tailor-kit/git-ui/api";

import { type Backend, BackendError } from "../commands/backend";
import type { DryRun } from "../commands/types";

/** Reads the graph's commit details need; everything else is refused in a preview. */
const READS = new Set<string>([
  "status",
  "diff",
  "log",
  "branches",
  "revParse",
  "show",
  "fileLog",
  "remotes",
  "stashes",
  "lastAction",
  "workingCopy",
  "fileTree",
  "blob",
  "blame",
  "searchHistory",
  "reflog",
  "commitInfo",
  "identity",
  "verify",
]);

const refused = () =>
  Promise.reject(new BackendError("shell", "This is a dry run: accept it to do this, or discard it."));

/** The preview's `GitApi` on top of the repository's. */
export function previewGit(git: GitApi, backend: Backend, dry: DryRun): GitApi {
  const own: Partial<GitApi> = {
    graph: async (q) => ((q.skip ?? 0) > 0 ? { ...dry.graph, commits: [], more: false } : { ...dry.graph, more: false }),
    refs: async () => dry.graph.refs,
    // A commit of the dry run is in memory only: its files are the dry run's.
    changes: (from, to) => git.changes(from, to).catch(() => dry.files),
    fileDiff: (from, to, path) => git.fileDiff(from, to, path).catch(() => backend.dryRun.fileDiff(dry.id, path)),
  };
  return new Proxy(git, {
    get(target, key, receiver) {
      if (typeof key === "string" && key in own) return own[key as keyof GitApi];
      const value: unknown = Reflect.get(target, key, receiver);
      if (typeof value !== "function") return value;
      if (typeof key === "string" && READS.has(key)) return (value as (...a: unknown[]) => unknown).bind(target);
      return refused;
    },
  });
}

/** `host` with the preview's Git, no extensions and views that stay in the preview. */
export function previewHost(host: GitHost, backend: Backend, dry: DryRun): GitHost {
  const git = previewGit(backend.git, backend, dry);
  const shownBackend = new Proxy(backend, {
    get: (target, key, receiver) => (key === "git" ? git : Reflect.get(target, key, receiver)),
  });
  const own: Record<string, unknown> = {
    backend: shownBackend,
    extensions: null,
    cacheScope: `dryrun:${dry.id}`,
    show: () => {},
  };
  return new Proxy(host, {
    get: (target, key, receiver) => (typeof key === "string" && key in own ? own[key] : Reflect.get(target, key, receiver)),
  });
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// RepoTailor's `GitHost` (seam N6): the Git views of `@tailor-kit/git-ui` talk to this, not to
// `AppState`. Reads are getters so they stay reactive. RepoTailor has no files of its own, so there
// is no `content` part: the views work as plain Git. Nothing here is persisted (the repository is
// the truth): the per-device storage the views ask for lives in memory only.

import {
  type GitBrand,
  type GitExtension,
  type GitHost,
  type GitViews,
  type RepositoryEntry,
} from "@tailor-kit/git-ui";
import { HintStore, type Command, type ShellStorage } from "@tailor-kit/shell";

import { wave1Extensions, wave2Extensions, wave3Extensions, wave4Extensions, wave7Extensions, wave8Extensions } from "../extensions";
import { assertUnique } from "../addons";
import { VizState } from "../viz/state.svelte";
import { keyboardSettings } from "../settings/keys-store.svelte";
import { graphSelection } from "../shell/graph-selection";
import type { AppState } from "./app.svelte";

export const RPT_BRAND: GitBrand = {
  productName: "RepoTailor",
  commitMime: "application/x-repotailor-commit",
  refNamespace: "repotailor",
  scopeNoun: "repository",
  webRepositoryHint: null,
};

/** Per-device settings of the views, kept for the session only. */
export function memoryStorage(): ShellStorage {
  const values = new Map<string, unknown>();
  return {
    load: (key, fallback, valid) => {
      const value = values.get(key);
      return valid(value) ? value : fallback;
    },
    store: (key, value) => {
      if (value === undefined) values.delete(key);
      else values.set(key, value);
    },
  };
}

/** RepoTailor's own Git actions, offered through the views' extension point: its "Blame" (id `blame`,
 *  inline) replaces the kit's built-in one on files; folders get none. "File history" is the kit's. */
function coreExtension(views: GitViews): GitExtension {
  return {
    id: "repotailor",
    gitActions: (_ctx, target) =>
      target.kind === "file" && !target.directory
        ? [{ id: "blame", label: "Blame", icon: "user", inline: true, run: () => views.open({ kind: "blame", path: target.path, rev: target.rev }) }]
        : [],
  };
}

export function createGitHost(app: AppState, views: GitViews): GitHost {
  const storage = memoryStorage();
  const viz = new VizState(app);
  const all = [
    coreExtension(views),
    ...wave1Extensions({ app, views }),
    ...wave2Extensions({ app, views }),
    ...wave3Extensions({ app, views }),
    ...wave4Extensions({ app, views }),
    ...wave7Extensions({ app, views }),
    ...wave8Extensions({ app, views, host: () => host }),
    // Add-ons come last; a repeated id is an error at start, never a silent override.
    ...(app.addons.extensions?.({ app, views }) ?? []),
  ];
  assertUnique("extension", all.map((e) => e.id));
  const extensions = { extensions: all, ctx: null };
  const host: GitHost = {
    backend: app.backend,
    brand: RPT_BRAND,
    get activeRepository() {
      return app.activeTab?.id ?? null;
    },
    get repositories(): readonly RepositoryEntry[] {
      return app.set.tabs.map((t) => ({ id: t.id, name: t.name, location: t.location, root: t.id, linked: t.linked }));
    },
    get reloadCount() {
      return app.reloadCount;
    },
    cacheScope: null,
    get commitPrefill() {
      return app.commitDraft;
    },
    get dialogOpen() {
      return app.dialog !== null;
    },
    unsaved: () => [],
    reload: () => app.reload(),
    show: (view) => views.open(view),
    showDialog: (dialog) => app.showDialog(dialog),
    takeCommitPrefill: () => app.takeCommitDraft(),
    adoptRepository: (entry) => app.open(entry.root),
    notifyError: (message) => {
      app.error = message;
    },
    commands: (v): Command[] => [{ id: "rpt-files", label: "Git: Browse files", run: () => v.open({ kind: "file", path: "/" }) }],
    get keyboard() {
      return { vim: keyboardSettings.vim };
    },
    viz: { diffMinimap: true, blameAge: true, fileActivity: (path) => viz.fileActivity(path) },
    selected: graphSelection(app),
    extensions,
    storage,
    hints: new HintStore(storage),
  };
  return host;
}

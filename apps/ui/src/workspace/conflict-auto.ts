// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand C: the conflict view opens by itself. After every reload the status is looked at;
// when files are conflicted and no merge view is open, it opens, once per conflict episode (an
// episode ends when no file is conflicted any more), so closing it by hand is respected.

import type { GitViews } from "@tailor-kit/git-ui";

import type { AppState } from "../state/app.svelte";

const episode = new WeakMap<AppState, string | null>();

export async function openConflictsIfAny(app: AppState, views: GitViews): Promise<void> {
  const tab = app.activeTab?.id ?? null;
  if (tab === null) return;
  let conflicted = false;
  try {
    conflicted = (await app.backend.git.status()).files.some((f) => f.state === "conflicted");
  } catch {
    return;
  }
  if (!conflicted) {
    episode.set(app, null);
    return;
  }
  if (episode.get(app) === tab) return;
  episode.set(app, tab);
  if (app.activeTab?.id !== tab) return;
  if (views.current?.kind === "merge" || views.current?.kind === "text-merge") return;
  views.open({ kind: "merge" });
}

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The commit selected in a commit graph becomes the shell's selection (`GitHost.selected` of the
// kit): ⌘⇧E and the AI actions of the context bar then act on it, and Back/Forward remember it.
// The graph shows the details itself, so the inspector does not open on its own for it. When the
// graph closes, its selection is withdrawn, unless something else was selected meanwhile.

import type { GitGraphCommit } from "@tailor-kit/git-ui/types";

import type { SelectOptions, ShellSelection } from "./layout.svelte";

export interface Selectable {
  readonly selection: ShellSelection;
  select(selection: ShellSelection, options?: SelectOptions): void;
}

const only = (s: ShellSelection, oid: string) => s.commit === oid && !s.path && !s.ref && !s.line;

export function graphSelection(app: Selectable): (commit: GitGraphCommit | null) => void {
  let mine: string | null = null;
  return (commit) => {
    if (commit) {
      mine = commit.oid;
      if (!only(app.selection, commit.oid)) app.select({ commit: commit.oid }, { reveal: false });
      return;
    }
    if (mine !== null && only(app.selection, mine)) app.select({}, { reveal: false });
    mine = null;
  };
}

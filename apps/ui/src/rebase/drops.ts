// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// What a drop in the commit graph offers (wave 3, strand A; the kit's `GitExtension.graphDrops`).
// The graph asks while the drag moves, so `dropActions` is synchronous and only looks at the
// names; whatever needs the repository happens when a choice runs. Every choice plans first and
// runs only on confirmation: copying a commit and merging open the kit's plan dialog
// (`openGitWizard`), a rebase opens the editor with its preview. Each is one operation, taken
// back with ⌘/Ctrl+Z.
//
// - a commit on a branch label: copy the commit there (cherry-pick);
// - a branch on a branch: merge it in, or rebase it onto the other;
// - a commit on another row: move it there, an interactive rebase of the current branch's commits
//   with the editor opened on the new order.

import { openGitWizard, type ExtensionAction, type GitHost, type GraphDropTarget } from "@tailor-kit/git-ui";

import type { RebaseRequest } from "../commands/types";
import { refName } from "../dryrun/text";
import { reorderForDrop } from "./model";
import type { RebaseStore } from "./state.svelte";

const LOCAL = "refs/heads/";

const isLocal = (ref: string) => ref.startsWith(LOCAL);
const isRebasable = (ref: string) => ref.startsWith(LOCAL) || ref.startsWith("refs/remotes/");

/** The kit's dialog openers only use `showDialog`; the views' host is not handed to extensions. */
function dialogs(store: RebaseStore): GitHost {
  return { showDialog: (d: Parameters<GitHost["showDialog"]>[0]) => store.app.showDialog(d) } as unknown as GitHost;
}

/** Runs `then` with `branch` checked out: asks to switch first when it is not (the plan of the
 *  switch is shown by its own dialog), and stops when that was cancelled. */
async function onBranch(store: RebaseStore, branch: string, then: () => Promise<unknown>): Promise<void> {
  await store.refresh();
  const here = store.place(store.app.activeTab?.id ?? "").branch;
  if (here !== branch) {
    const done = await openGitWizard(dialogs(store), { kind: "switch", preset: { target: branch } });
    if (!done) return;
    await store.app.reload();
  }
  await then();
}

async function guarded(store: RebaseStore, run: () => Promise<unknown>): Promise<void> {
  try {
    await run();
  } catch (e) {
    store.fail(e);
  }
}

/** The plan dialog of `kind`, then the views read again (the "Undo" hint comes with the write). */
async function wizard(store: RebaseStore, kind: "cherry-pick" | "merge", preset: Record<string, unknown>): Promise<void> {
  await store.baseline();
  const done = await openGitWizard(dialogs(store), { kind, preset });
  if (done) {
    await store.app.reload();
    await store.refresh();
  }
}

/** Moves `commit` next to `target` in the commits of the current branch: the editor opens on that order. */
export async function reorder(store: RebaseStore, commit: string, target: string, position: "above" | "below"): Promise<void> {
  const rebase = store.app.backend.rebase;
  // The todo of the commits after the older one's parent holds both.
  for (const first of [commit, target]) {
    const request: RebaseRequest = { onto: `${first}^`, upstream: `${first}^` };
    const todo = await rebase.todo(request).catch(() => null);
    if (!todo) continue;
    const ids = todo.items.map((i) => i.step.commit);
    if (!ids.includes(commit) || !ids.includes(target)) continue;
    const order = reorderForDrop(ids, commit, target, position);
    if (!order) {
      store.fail(new Error("The commit is already there; nothing would change."));
      return;
    }
    store.openEditor(request, order);
    return;
  }
  throw new Error("These two commits are not on the line of the current branch, so they cannot be reordered here.");
}

export function dropActions(store: RebaseStore, drop: GraphDropTarget): readonly ExtensionAction[] {
  const source = drop.source;
  const out: ExtensionAction[] = [];

  if (source.kind === "commit") {
    if (drop.ref && isLocal(drop.ref)) {
      const name = refName(drop.ref);
      const here = store.place(drop.repository).branch === name;
      out.push({
        id: "cherry-pick",
        label: here ? `Copy this commit onto ${name} (cherry-pick)…` : `Switch to ${name}, then copy this commit there…`,
        icon: "commit",
        run: () => guarded(store, () => onBranch(store, name, () => wizard(store, "cherry-pick", { commit: source.commit }))),
      });
    } else if (!drop.ref && source.commit !== drop.commit) {
      out.push({
        id: "reorder",
        label: drop.position === "above" ? "Move the commit above this one (interactive rebase)…" : "Move the commit below this one (interactive rebase)…",
        icon: "history",
        run: () => guarded(store, () => reorder(store, source.commit, drop.commit, drop.position)),
      });
    }
    return out;
  }

  // A branch label dragged: a branch onto a branch (label), or onto a commit.
  const from = source.ref;
  const fromName = refName(from);
  if (drop.ref && drop.ref !== from && isRebasable(drop.ref)) {
    const to = drop.ref;
    const toName = refName(to);
    if (isLocal(to) && isRebasable(from)) {
      out.push({
        id: "merge",
        label: `Merge ${fromName} into ${toName}…`,
        icon: "merge",
        run: () => guarded(store, () => onBranch(store, toName, () => wizard(store, "merge", { from: fromName }))),
      });
    }
    if (isLocal(from)) {
      out.push({
        id: "rebase",
        label: `Rebase ${fromName} onto ${toName}…`,
        icon: "branch",
        run: () => store.openEditor({ branch: fromName, onto: toName }),
      });
    }
  } else if (!drop.ref && isLocal(from) && drop.commit !== source.commit) {
    out.push({
      id: "rebase-onto",
      label: `Rebase ${fromName} onto this commit…`,
      icon: "branch",
      run: () => store.openEditor({ branch: fromName, onto: drop.commit }),
    });
  }
  return out;
}

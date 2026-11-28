// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand A: Interactive rebase through the kit's extension points.
//
// - Views: the editor (`rebase/editor`, props `{ request, order? }`) and the progress of a rebase
//   that stopped (`rebase/progress`).
// - Actions: on a branch, tag or remote branch "Rebase onto…" (the current branch, interactive),
//   on the current branch "Interactive rebase…" onto its upstream, on a commit "Interactive
//   rebase from here…", on the repository "Pull with rebase" and, while a rebase is in progress,
//   an inline action that says where it stands and opens the progress.
// - Hints at the top of the Git views while a rebase is in progress.
// - `graphDrops`: drag a commit onto a branch (cherry-pick), a branch onto a branch (merge or
//   rebase), a commit onto another row (reorder as an interactive rebase); see `rebase/drops.ts`.

import type { ExtensionAction, GitExtension } from "@tailor-kit/git-ui";

import { refName } from "../dryrun/text";
import { dropActions } from "../rebase/drops";
import { fromCommit } from "../rebase/model";
import SquashDialog from "../rebase/SquashDialog.svelte";
import RebaseEditorView from "../rebase/RebaseEditorView.svelte";
import RebaseProgressView from "../rebase/RebaseProgressView.svelte";
import { bindRebase, position, why } from "../rebase/state.svelte";
import type { ExtensionDeps } from "./index";

export function rebaseExtension(deps: ExtensionDeps): GitExtension | null {
  const store = bindRebase(deps);

  /** "Interactive rebase…" on the current branch: its commits since its upstream. */
  const onUpstream = () => {
    const { branch, upstream } = store.place(deps.app.activeTab?.id ?? "");
    if (!branch) return store.fail(new Error("You are not on a branch. Switch to one first."));
    if (!upstream) return store.fail(new Error(`${branch} has no upstream branch. Use “Rebase onto…” on another branch to choose what to rebase onto.`));
    store.openEditor({ onto: upstream });
  };

  /** Cherry-picks the commits, oldest first; each one is its own operation with a plan and an undo. */
  async function cherryPickAll(commits: readonly string[]): Promise<void> {
    const git = deps.app.backend.git;
    try {
      for (const commit of [...commits].reverse()) {
        const action = { action: "cherry-pick" as const, commit };
        const plan = await git.plan(action);
        if (plan.blocked) throw new Error(plan.blocked.message);
        await git.apply(action);
      }
      await deps.app.reload();
    } catch (e) {
      store.fail(e);
      await deps.app.reload();
    }
  }

  return {
    id: "rebase",
    gitViews: () => [
      { id: "editor", title: "Interactive rebase", icon: "commit", component: RebaseEditorView },
      { id: "progress", title: "Rebase", icon: "commit", component: RebaseProgressView },
    ],
    gitActions: (_ctx, target): readonly ExtensionAction[] => {
      switch (target.kind) {
        case "repository": {
          const p = store.get(target.repository);
          if (p) {
            const at = position(p);
            return [
              {
                id: "progress",
                label: `Rebase paused: step ${at.at} of ${at.of}`,
                icon: "warning",
                inline: true,
                run: () => store.openProgress(),
              },
            ];
          }
          return [
            { id: "interactive", label: "Interactive rebase…", icon: "commit", run: onUpstream },
            { id: "pull", label: "Pull with rebase", icon: "pull", run: () => store.pull() },
          ];
        }
        case "ref": {
          if (store.get(target.repository)) return [];
          const name = refName(target.ref);
          if (target.ref === `refs/heads/${store.place(target.repository).branch}`) {
            return [{ id: "interactive", label: "Interactive rebase…", icon: "commit", run: onUpstream }];
          }
          return [{ id: "onto", label: `Rebase onto ${name}…`, icon: "branch", run: () => store.openEditor({ onto: name }) }];
        }
        case "commit":
          if (store.get(target.repository)) return [];
          return [{ id: "from", label: "Interactive rebase from here…", icon: "commit", run: () => store.openEditor(fromCommit(target.commit)) }];
        case "commits": {
          // Wave 8: several commits selected in the graph (Shift+click).
          if (store.get(target.repository) || target.commits.length < 2) return [];
          const n = target.commits.length;
          const commits = target.commits;
          return [
            {
              id: "squash",
              label: `Squash ${n} commits…`,
              icon: "commit",
              run: () =>
                void deps.app.showDialog({
                  title: `Squash ${n} commits`,
                  width: 640,
                  component: SquashDialog,
                  props: { backend: deps.app.backend, commits, baseline: () => store.baseline(), done: (out: Parameters<typeof store.settle>[0]) => void store.settle(out) },
                }),
            },
            {
              id: "cherry-pick",
              label: `Cherry-pick ${n} commits`,
              icon: "copy",
              run: () => void cherryPickAll(commits),
            },
            {
              id: "compare",
              label: "Compare first and last",
              icon: "compare",
              run: () => deps.views.open({ kind: "compare", from: commits[commits.length - 1]!, to: commits[0]! }),
            },
          ];
        }
        default:
          return [];
      }
    },
    gitHints: (_ctx, target) => {
      const p = store.get(target.repository);
      if (!p) return [];
      const at = position(p);
      return [
        {
          // A new step is a new hint, even after the last one was dismissed.
          id: `paused-${p.orig_head.slice(0, 12)}-${at.at}-${p.stop}`,
          text: `Rebase paused at step ${at.at} of ${at.of}. ${why(p)}`,
          scope: "target",
          actions: [
            { label: "Show", run: () => store.openProgress() },
            {
              label: "Abort rebase",
              dismiss: true,
              run: async () => {
                try {
                  await store.baseline();
                  await deps.app.backend.rebase.abort();
                  await store.settle(null);
                } catch (e) {
                  store.fail(e);
                }
              },
            },
          ],
        },
      ];
    },
    graphDrops: (_ctx, drop) => dropActions(store, drop),
  };
}

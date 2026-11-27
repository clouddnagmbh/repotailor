// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Strand F: helpers of the commit form and the pull request after a push. The commit, push, pull
// and conflict views are the kit's own (`GitPanel`, `GitWizard`, the merge views); GitTailor adds
// next to the commit message: the commit template (`commit.template`), Conventional Commit help
// and "Change last commit" (the kit's amend wizard: plan, backup ref, undo). On the repository and
// on a published branch: "Create pull request…" (GitHub; the token lives in the keychain).
// ⌘/Ctrl+Enter anywhere goes to the commit message.

import { openGitWizard, openNewPull, type ExtensionAction, type ExtensionHint, type GitExtension, type GitHost } from "@tailor-kit/git-ui";

import ConventionalCommitDialog from "./ConventionalCommitDialog.svelte";
import type { ExtensionDeps } from "./index";
import PullTokenDialog from "./PullTokenDialog.svelte";
import { SyncState } from "./sync-state.svelte";

/** ⌘/Ctrl+Enter outside a field goes to the commit message; inside it the kit's form commits
 *  with the same keys. Two keystrokes from app start to a commit (`commit_keystrokes`). */
export function commitShortcut(target: Window): () => void {
  const mac = /Mac/.test(target.navigator.platform);
  const keydown = (e: KeyboardEvent) => {
    if (e.key !== "Enter" || !(mac ? e.metaKey : e.ctrlKey) || e.shiftKey || e.altKey || e.defaultPrevented) return;
    const el = e.target as HTMLElement | null;
    if (el?.closest("input, textarea, select, [contenteditable='true'], [role='dialog']")) return;
    const field = target.document.querySelector<HTMLTextAreaElement>('textarea[data-testid="git-message"]');
    if (!field) return;
    e.preventDefault();
    field.focus();
  };
  target.addEventListener("keydown", keydown);
  return () => target.removeEventListener("keydown", keydown);
}

export function syncExtension(deps: ExtensionDeps): GitExtension | null {
  const { app } = deps;
  const state = new SyncState(app);
  if (typeof window !== "undefined") commitShortcut(window);
  // The kit's dialog openers only use `showDialog`; the views' host is not handed to extensions.
  const dialogs = { showDialog: (d: Parameters<GitHost["showDialog"]>[0]) => app.showDialog(d) } as unknown as GitHost;

  /** The token first if there is none, then the kit's "Create pull request" dialog. */
  const createPull = async (head?: string) => {
    try {
      const review = state.review ?? (await app.backend.review.repo());
      if (!review) {
        app.error = "The origin of this repository is on no Git host GitTailor knows. Add it under Settings, Hosts, to open pull requests there.";
        return;
      }
      if (!(await app.backend.review.hasToken(review.host))) {
        const saved = await app.showDialog({
          title: `Token for ${review.host}`,
          width: 480,
          component: PullTokenDialog,
          props: { backend: app.backend, host: review.host, stored: false },
        });
        if (saved !== true) return;
      }
      await openNewPull(dialogs, head ? { head } : {});
    } catch (e) {
      app.error = e instanceof Error ? e.message : String(e);
    }
  };

  const token = async () => {
    const review = state.review;
    if (!review) return;
    const stored = await app.backend.review.hasToken(review.host).catch(() => false);
    await app.showDialog({
      title: `Token for ${review.host}`,
      width: 480,
      component: PullTokenDialog,
      props: { backend: app.backend, host: review.host, stored },
    });
  };

  return {
    id: "sync",
    commitFormActions(_ctx, target): readonly ExtensionAction[] {
      const actions: ExtensionAction[] = [];
      const template = state.template;
      if (template !== null) {
        actions.push({
          id: "template",
          label: "Use commit template",
          icon: "file-text",
          run: () => {
            const current = target.message.get().trim();
            target.message.set(current ? `${template}\n\n${current}` : template);
          },
        });
      }
      actions.push(
        {
          id: "conventional",
          label: "Conventional commit…",
          icon: "edit",
          run: () =>
            app.showDialog({
              title: "Conventional commit",
              width: 480,
              component: ConventionalCommitDialog,
              props: { message: target.message.get(), apply: (text: string) => target.message.set(text) },
            }),
        },
        {
          id: "amend",
          label: "Change last commit…",
          icon: "history",
          run: async () => {
            const message = target.message.get().trim();
            const done = await openGitWizard(dialogs, {
              kind: "amend",
              preset: { ...(message ? { message } : {}), paths: target.staged ? [] : target.paths.map((p) => (p.startsWith("/") ? p : `/${p}`)) },
            });
            if (done) {
              target.message.set("");
              await app.reload();
            }
          },
        },
      );
      return actions;
    },
    gitActions(_ctx, target): readonly ExtensionAction[] {
      if (target.kind === "repository" && state.review) {
        return [
          { id: "pull-request", label: "Create pull request…", icon: "review", run: () => createPull() },
          { id: "pull-token", label: `Access token for ${state.review.host}…`, icon: "key", run: token },
        ];
      }
      if (target.kind === "ref" && state.review && target.ref.startsWith("refs/heads/")) {
        const head = target.ref.slice("refs/heads/".length);
        return [{ id: "pull-request", label: "Create pull request…", icon: "review", run: () => createPull(head) }];
      }
      return [];
    },
    gitHints(_ctx, target): readonly ExtensionHint[] {
      const branch = state.pullBranch;
      if (target.view !== "changes" || !branch) return [];
      return [
        {
          id: `pull-request:${branch}`,
          scope: "target",
          text: `${branch} is on the server. Open a pull request for it?`,
          actions: [{ label: "Create pull request", run: () => createPull(branch) }],
        },
      ];
    },
  };
}
